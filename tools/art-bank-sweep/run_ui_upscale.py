"""Run the Real-ESRGAN x4 UI upscale file by file, with validation and retries.

`upscayl-bin` in directory mode loses the Vulkan device after a few dozen
pictures on this machine (`vkQueueSubmit failed -4`, `VK_ERROR_DEVICE_LOST`) and
leaves fully transparent or noisy PNGs behind; it also keeps a stale output file
instead of overwriting it. This driver starts one process per picture (a fresh
Vulkan context), writes to a scratch file, checks the result against the identity
preview and retries a failed picture a few times.

Validation: the output is exactly `x4` of the input, it is not fully black or
fully transparent, its downscaled mean absolute error against the identity
preview is below `--max-delta`, and its mean horizontal gradient is below
`--max-noise`. The gradient is the device-loss discriminator: a real x4 result is
smooth (<= 22), while a lost-device frame is pure noise (~55). The AI alpha
channel is ignored: `quantize-ui` takes coverage from the original picture, and
`realesrgan-x4plus` sometimes writes a binary alpha mask of its own (e.g.
`BGRSCRNR`).
"""

import argparse
import os
import shutil
import subprocess
import sys
import time

from PIL import Image
import numpy as np


def mae_against(identity_path, output_path, expected_size):
    identity = np.asarray(Image.open(identity_path).convert("RGB")).astype(np.int16)
    output = Image.open(output_path)

    if output.size != expected_size:
        return None, None, None, "size"

    rgba = np.asarray(output.convert("RGBA"))

    # A uniform source (e.g. the fully black `REPORTS` window) gives the network
    # nothing to draw; its output is a flat field, possibly with a zero alpha
    # channel. There is no drift to measure: accept the size and let the
    # quantizer write the palette colour.
    if float(identity.std()) == 0.0:
        return 0.0, 1.0, 0.0, "ok"

    if int(rgba[..., 3].max()) == 0:
        return None, None, None, "transparent"

    rgb = output.convert("RGB")
    array = np.asarray(rgb).astype(np.int16)

    if int(array.max()) == 0:
        return None, None, None, "black"

    shrunk = rgb.resize((identity.shape[1], identity.shape[0]), Image.BOX)
    delta = float(np.abs(np.asarray(shrunk).astype(np.int16) - identity).mean())

    # A device-loss result keeps the size and opacity but is pure high-frequency
    # noise (`ZOOMPNL1..7`): adjacent texels of a real x4 upscale are almost
    # always close, so the mean horizontal gradient is a clean discriminator
    # (noise ~55, every real result <= 22).
    luma = np.asarray(rgb.convert("L")).astype(np.float32)
    noise = float(np.abs(np.diff(luma, axis=1)).mean()) if luma.shape[1] > 1 else 0.0

    left = identity.mean(axis=2).astype(np.float64).ravel()
    right = np.asarray(shrunk.convert("L")).astype(np.float64).ravel()

    if left.std() == 0.0 or right.std() == 0.0:
        correlation = 0.0
    else:
        correlation = float(np.corrcoef(left, right)[0, 1])

    return delta, correlation, noise, "ok"


def prepare_input(source, scratch_dir, minimum=(256, 128)):
    """Pad a small picture to `minimum` with magenta.

    `realesrgan-x4plus` (ncnn) fails on small inputs: a 29×7 marker comes back
    with a corrupted alpha channel, and a 130×19 strip is reproduced as pure
    noise unless the canvas is at least 256×128. A magenta pad keeps the network
    in its normal range and the crop afterwards removes the padding.
    """
    image = Image.open(source).convert("RGBA")
    width = max(image.width, minimum[0])
    height = max(image.height, minimum[1])

    if width == image.width and height == image.height:
        return source, None

    left = (width - image.width) // 2
    top = (height - image.height) // 2
    padded = Image.new("RGBA", (width, height), (255, 0, 255, 255))
    padded.alpha_composite(image, (left, top))
    path = os.path.join(scratch_dir, "pad_" + os.path.basename(source))
    padded.save(path)

    return path, (left, top, image.width, image.height)


def _accepted(state, delta, correlation, noise, args):
    """A pass is accepted on size/alpha sanity, MAE and the noise metric.

    `correlation` is kept for diagnostics only: on a thin strip that is mostly a
    flat field (`BARTAPE3`, magenta cut-outs) it is unstable and can go negative,
    while the colours are clearly the identity ones. The high-frequency gradient
    is the reliable device-loss discriminator.
    """
    if state != "ok" or delta is None or noise is None:
        return False

    return delta <= args.max_delta and noise <= args.max_noise


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--in", dest="input", required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("--bin", required=True)
    parser.add_argument("--models", required=True)
    parser.add_argument("--tmp", required=True)
    parser.add_argument("--factor", type=int, default=4)
    parser.add_argument("--tile", type=int, default=128)
    parser.add_argument("--max-delta", type=float, default=25.0)
    parser.add_argument("--max-noise", type=float, default=40.0)
    parser.add_argument("--retries", type=int, default=4)
    args = parser.parse_args()

    os.makedirs(args.out, exist_ok=True)
    os.makedirs(args.tmp, exist_ok=True)

    names = sorted(name for name in os.listdir(args.input) if name.lower().endswith(".png"))
    print(f"pictures: {len(names)}", flush=True)
    failed = []
    started = time.time()

    for index, name in enumerate(names, start=1):
        source = os.path.join(args.input, name)
        target = os.path.join(args.out, name)
        expected = (
            Image.open(source).width * args.factor,
            Image.open(source).height * args.factor,
        )

        if os.path.exists(target):
            delta, correlation, noise, state = mae_against(source, target, expected)

            if _accepted(state, delta, correlation, noise, args):
                continue

        scratch = os.path.join(args.tmp, name)
        padded_input, crop = prepare_input(source, args.tmp)

        for attempt in range(1, args.retries + 1):
            if os.path.exists(scratch):
                os.remove(scratch)

            command = [
                args.bin,
                "-i",
                padded_input,
                "-o",
                scratch,
                "-n",
                "realesrgan-x4plus",
                "-s",
                str(args.factor),
                "-t",
                str(args.tile),
                "-j",
                "1:1:1",
                "-m",
                args.models,
                "-f",
                "png",
            ]

            try:
                result = subprocess.run(
                    command, capture_output=True, text=True, timeout=300
                )
            except subprocess.TimeoutExpired:
                print(f"[{index}/{len(names)}] {name}: timeout", flush=True)
                continue

            if result.returncode != 0 or not os.path.exists(scratch):
                print(
                    f"[{index}/{len(names)}] {name}: exit {result.returncode} "
                    f"({result.stderr.strip().splitlines()[-1:]})",
                    flush=True,
                )
                time.sleep(2)
                continue

            if crop is not None:
                left, top, width, height = crop
                upscaled = Image.open(scratch)
                upscaled.crop(
                    (
                        left * args.factor,
                        top * args.factor,
                        (left + width) * args.factor,
                        (top + height) * args.factor,
                    )
                ).save(scratch)

            delta, correlation, noise, state = mae_against(source, scratch, expected)

            if _accepted(state, delta, correlation, noise, args):
                shutil.move(scratch, target)
                break

            print(
                f"[{index}/{len(names)}] {name}: attempt {attempt} rejected "
                f"({state}, delta {delta}, corr {correlation}, noise {noise})",
                flush=True,
            )
            time.sleep(2)
        else:
            failed.append(name)

        if index % 25 == 0:
            elapsed = time.time() - started
            print(
                f"[{index}/{len(names)}] {elapsed:.0f}s, failed {len(failed)}",
                flush=True,
            )

    print(f"done in {time.time() - started:.0f}s, failed {len(failed)}", flush=True)

    if failed:
        print("failed:", ", ".join(failed), flush=True)
        sys.exit(1)


if __name__ == "__main__":
    main()
