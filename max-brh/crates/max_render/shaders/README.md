# Шейдеры презентации (FXAA/SMAA/блум)

Исходники и **прекомпилированные** `.spv`, которые вкомпилированы в
`max_render::gpu_present` через `include_bytes!`. Сборке клиента GLSL-компилятор
не нужен; `build.rs` следит за этими файлами, поэтому пересобранный `.spv`
действительно попадает в бинарник.

| Файл | Что это |
|---|---|
| `fxaa.vert` / `fxaa.frag` | один проход FXAA (`AaMode::Fxaa`) |
| `smaa.vert` | общий fullscreen-треугольник трёх SMAA-проходов |
| `smaa_edge.frag` | SMAA проход 1 — обнаружение краёв (лума, point-сэмплер) |
| `smaa_blend.frag` | SMAA проход 2 — веса смешивания (linear; LUT `AreaTex`/`SearchTex`) |
| `smaa_neighbor.frag` | SMAA проход 3 — смешивание соседей |
| `smaa.hlsl` | **эталонная** реализация SMAA 1x (ветка `SMAA_GLSL_4`), включается через `#include` |
| `SMAA_LICENSE.txt` | лицензия эталонного SMAA (MIT-подобная, с атрибуцией) |
| `luts/area_tex.bin` | `AreaTex` 160×560, RG8 (179 200 Б) |
| `luts/search_tex.bin` | `SearchTex` 64×16, R8 (1 024 Б) |
| `bloom.vert` | общий fullscreen-треугольник семи проходов блума |
| `bloom_bright.frag` | блум B1/B1f — эмиссив-маски (огонь+бирюза+топливо / вспышки) + регионы (§2.5) + даунскейл до ¼ (`BrightParams`) |
| `bloom_blur.frag` | блум B2/B3 — сепарабельный Gaussian, направление в uniform `BlurParams` |
| `bloom_composite.frag` | блум B4 — аддитивный композит кадра и двух размытых масок (`BloomCompositeParams`, `BLOOM_FUEL`) |

## Перегенерация SPIR-V

Нужен `glslangValidator` (Vulkan SDK или release Khronos glslang; начиная с 16.x
бинарник называется `glslang`, флаги те же). SMAA-обёртки используют
`#include "smaa.hlsl"` (`GL_GOOGLE_include_directive`), поэтому каталог шейдеров
передаётся через `-I`.

```sh
cd max-brh/crates/max_render/shaders

glslangValidator -V --target-env vulkan1.0 -o fxaa.vert.spv fxaa.vert
glslangValidator -V --target-env vulkan1.0 -o fxaa.frag.spv fxaa.frag

glslangValidator -V --target-env vulkan1.0 -I. -o smaa.vert.spv smaa.vert
glslangValidator -V --target-env vulkan1.0 -I. -o smaa_edge.frag.spv smaa_edge.frag
glslangValidator -V --target-env vulkan1.0 -I. -o smaa_blend.frag.spv smaa_blend.frag
glslangValidator -V --target-env vulkan1.0 -I. -o smaa_neighbor.frag.spv smaa_neighbor.frag

# Блум огней заводов (bloom-design.md §8)
glslangValidator -V --target-env vulkan1.0 -o bloom.vert.spv bloom.vert
glslangValidator -V --target-env vulkan1.0 -o bloom_bright.frag.spv bloom_bright.frag
glslangValidator -V --target-env vulkan1.0 -o bloom_blur.frag.spv bloom_blur.frag
glslangValidator -V --target-env vulkan1.0 -o bloom_composite.frag.spv bloom_composite.frag
```

SPIR-V 1.0 (`--target-env vulkan1.0`) — минимум для Vulkan 1.0; флаг `-V`
обязателен (SPIR-V, а не OpenGL SPIR-V).

Порядок ресурсов у всех проходов один (конвенция SDL3 GPU): `set 2` —
фрагментные сэмплеры (FXAA/SMAA edge — 1, SMAA blend — 3, блум B1/B1f/B2/B2f —
1, блум B4 — 3), `set 3` — uniform-блок (`BlurParams` 32 Б std140,
`BrightParams` **112 Б** (4 int + `vec4 map[1]` + `vec4 fuel[5]`), `BloomCompositeParams`
16 Б). Константы эмиссива блума
(огонь `(180,100,0)`, бирюза `(20,96,132)`, вспышки `(252,252,144)`,
`(252,252,0)`, `(252,168,0)`, `(252,68,0)`, топливо `(108,168,12)`,
`(92,156,8)`, `(128,184,24)`, `BLOOM_EPS` = 3/255) продублированы в
`max_render::bloom` — это тест-замок `bloom_tests`, менять их можно только
парой. Регионы маски (`bloom-design.md` §2.5) — `BloomRegions` в том же модуле:
мап-контент-рект для огня/бирюзы/вспышек и три полосы `BARFUEL` + `VERTFUEL` +
`SMBRFUEL` для топлива, нормализованные `[x0,y0,x1,y1]`; цветовой тест тапа
проходит только внутри региона своего класса.

## LUT SMAA

`area_tex.bin` и `search_tex.bin` — сырые байты официальных `AreaTex.h` и
`SearchTex.h` из `iryoku/smaa` (`Textures/`). Формат: RG8 (два байта на тексель)
и R8 (один байт) соответственно, порядок строк — сверху вниз, как в исходном
массиве.

Пересборка из исходных `.h` (hex-массивы `areaTexBytes[]` / `searchTexBytes[]`):

```python
import re, pathlib
def parse(path, name):
    text = pathlib.Path(path).read_text(encoding="utf-8", errors="replace")
    body = re.search(r"unsigned char " + name + r"\[\]\s*=\s*\{(.*?)\};", text, re.S).group(1)
    body = re.sub(r"/\*.*?\*/", " ", body, flags=re.S)
    return bytes(int(v, 16) for v in re.findall(r"0x([0-9a-fA-F]{1,2})", body))

pathlib.Path("area_tex.bin").write_bytes(parse("AreaTex.h", "areaTexBytes"))
pathlib.Path("search_tex.bin").write_bytes(parse("SearchTex.h", "searchTexBytes"))
```

Размеры проверяются на компиляции (`const`-assert в `gpu_present`) и в
`gpu_aa_tests`: 160·560·2 = 179 200 и 64·16 = 1 024 байта.

## Проверка после перегенерации

```sh
# ручной гейт: Off/FXAA/SMAA + дамп AA-таргета для попиксельного сравнения
cargo run -p max_render --features sdl-from-source --example gpu_aa -- --aa smaa --dump smaa.ppm
# блум: A/B-дамп композитного таргета (off vs on) и стоимость цепочки
cargo run -p max_render --features sdl-from-source --example gpu_aa -- --aa smaa --bloom on --dump bloom.ppm
# стоимость проходов при S=2/S=4 (AA и блум; гейт блума ≤ 0.5 мс при S=4)
cargo run -p max_render --features sdl-from-source --release --example gpu_aa -- --bench
```

Гейты и числа зафиксированы в `max-brh-docs/development/gpu-aa-design.md`,
`max-brh-docs/development/bloom-design.md` и
`max-brh-docs/development/profiling.md`.
