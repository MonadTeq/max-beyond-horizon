/**
 * M.A.X.: Beyond Rust Horizon — game bridge for DeepSeek Harness.
 *
 * Serves an OpenAI-compatible `POST /chat/completions` endpoint on localhost.
 * The game's LLM driver (`max_ai_llm`) points its `base_url` at this server;
 * each request is forwarded to the official DeepSeek API using the Harness
 * account credential (`ctx.deepseekAccount.resolveToken`), so no API key is
 * stored in the game configuration. The upstream reply (tool_calls,
 * reasoning_content, usage) is returned unchanged, which makes the game play
 * against the same DeepSeek models the Harness itself uses.
 */
import { createServer } from 'node:http'

export const inject = ['deepseekAccount']

/** Row config with defaults; the plain object form keeps the bundle free of Harness-internal imports. */
const DEFAULTS = {
  port: 4413,
  host: '127.0.0.1',
  model: 'deepseek-flash',
  apiOrigin: 'https://api.deepseek.com',
  timeoutMs: 120000,
  maxBodyBytes: 4 * 1024 * 1024
}

/** Read the whole request body, capped at `maxBodyBytes`. */
function readBody(req, maxBodyBytes) {
  return new Promise((resolve, reject) => {
    const chunks = []
    let size = 0
    req.on('data', (chunk) => {
      size += chunk.length
      if (size > maxBodyBytes) {
        reject(new Error('request body too large'))
        req.destroy()
        return
      }
      chunks.push(chunk)
    })
    req.on('end', () => resolve(Buffer.concat(chunks).toString('utf8')))
    req.on('error', reject)
  })
}

function json(res, status, payload) {
  const body = JSON.stringify(payload)
  res.writeHead(status, {
    'content-type': 'application/json; charset=utf-8',
    'content-length': Buffer.byteLength(body),
    'access-control-allow-origin': '*'
  })
  res.end(body)
}

export function apply(ctx, rawConfig) {
  const config = { ...DEFAULTS, ...(rawConfig ?? {}) }
  const account = ctx.deepseekAccount
  const log = (level, ...args) => {
    try {
      ctx.logger?.[level]?.(`game-bridge: ${args[0]}`, ...args.slice(1))
    } catch {
      /* logging must never break the host */
    }
  }

  ctx.effect(() => {
    const server = createServer((req, res) => {
      // A sync catch-all: nothing in this handler may escape to the host loop.
      try {
        const path = (req.url ?? '/').split('?')[0]
        if (path === '/ping') {
          json(res, 200, { ok: true, model: config.model })
          return
        }
        if (req.method === 'OPTIONS') {
          res.writeHead(204, { 'access-control-allow-origin': '*' })
          res.end()
          return
        }
        if (req.method !== 'POST' || !path.endsWith('/chat/completions')) {
          json(res, 404, { error: { message: 'only POST /chat/completions is served', type: 'invalid_request_error' } })
          return
        }

        log('info', 'request received')
        readBody(req, config.maxBodyBytes)
          .then((body) => JSON.parse(body))
          .then((request) => forward(account, config, request, log))
          .then((upstream) => {
            json(res, 200, upstream.body)
          })
          .catch((error) => {
            log('warn', 'request failed: %s', String(error?.message ?? error))
            const status = error?.status ?? 500
            json(res, status, {
              error: {
                message: String(error?.message ?? 'internal bridge error'),
                type: status === 401 ? 'authentication_error' : 'bridge_error'
              }
            })
          })
      } catch (error) {
        log('error', 'handler crashed: %s', String(error?.stack ?? error))
        try {
          json(res, 500, { error: { message: 'internal bridge error', type: 'bridge_error' } })
        } catch {
          /* the socket is gone; nothing to answer */
        }
      }
    })

    // A failed listen must be reported, never crash the host.
    server.on('error', (error) => {
      log('error', 'server error: %s', String(error?.stack ?? error))
    })

    server.listen(config.port, config.host, () => {
      log('info', 'listening on http://%s:%d (model %s)', config.host, config.port, config.model)
    })

    return () => new Promise((resolve) => server.close(() => resolve()))
  })
}

/** Resolve the Harness account token for the official API origin. */
async function forward(account, config, request, log) {
  if (request.stream) {
    throw Object.assign(new Error('streaming is not supported yet'), { status: 400 })
  }

  log('info', 'resolving account token')
  const token = await account.resolveToken(config.apiOrigin)
  if (!token) {
    throw Object.assign(new Error('DeepSeek Harness account is not signed in'), { status: 401 })
  }
  log('info', 'token resolved, forwarding upstream')

  const body = { ...request }
  if (config.model) body.model = config.model

  log('info', 'waiting for upstream response')
  const controller = new AbortController()
  const timer = setTimeout(() => controller.abort(), config.timeoutMs)
  let text
  try {
    const upstream = await fetch(`${config.apiOrigin}/chat/completions`, {
      method: 'POST',
      headers: {
        'content-type': 'application/json',
        authorization: `Bearer ${token}`
      },
      body: JSON.stringify(body),
      signal: controller.signal
    })
    text = await upstream.text()
    log('info', 'upstream answered %s', upstream.status)
    if (!upstream.ok) {
      // Never call account.rejectToken here: it REMOVES the stored login and
      // signs the Harness out. The bridge is a read-only consumer of the token.
      throw Object.assign(new Error(`upstream rejected the request (${upstream.status})`), { status: upstream.status })
    }
  } catch (error) {
    if (error?.status) throw error
    throw Object.assign(new Error(`upstream request failed: ${error?.message ?? error}`), { status: 502 })
  } finally {
    clearTimeout(timer)
  }

  let parsed
  try {
    parsed = JSON.parse(text)
  } catch {
    throw Object.assign(new Error('upstream returned a non-JSON response'), { status: 502 })
  }

  const usage = parsed?.usage
  log('info', 'model=%s prompt=%s completion=%s', body.model, usage?.prompt_tokens ?? '?', usage?.completion_tokens ?? '?')
  return { body: parsed }
}
