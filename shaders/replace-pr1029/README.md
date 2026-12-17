# Replacement shaders from upstream PR 1029 (opt-in)

This is the replacement-shader set from
[`ka1qux/clancy-larp#1029`](https://github.com/ka1qux/clancy-larp/pull/1029),
at head `497585ad26a198c2ab8b878d90e23112f7e21892`, adapted only where the
local launcher/build naming differs.  The folder is built separately into
`target/shader-replace-pr1029` and is **not** selected by default.

Set `shader_replace = pr1029` in `options.ini` to launch with this set.  The
launcher passes its directory through `LARP_SHADER_REPLACE`; `on` keeps the
previous set and `off` keeps replacements disabled.  Remove the setting (or
use `on`) to return without retranslating cached shaders.

The set contains 94 HLSL replacements, up from 86.  Among other upstream
changes, native `float16_t` conversions require DXC's
`-enable-16bit-types`, which the build now passes for both replacement sets.
The sources still describe the upstream `clancy-*` paths in historical
comments; this fork's runtime continues to use `larp-*` and the existing
`LARP_SHADER_REPLACE` mechanism.
