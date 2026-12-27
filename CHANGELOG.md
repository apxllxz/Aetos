# Changelog

Changes of this fork (`iceboerg00/larp-amd`) on top of [gamingwithhomie/larp](https://github.com/gamingwithhomie/larp).
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [1.9.26] – 2026-12-26

Sistema 3: renderizador **Native PC da Tequila** (beta, opcional) integrado ao
launcher, com patch para AMD/RDNA 2; e correção do mojibake do launcher.

### Corrigido — Launcher (textos corrompidos / mojibake)

- **Sintoma:** no launcher local 1.9.26, ícones e acentos apareciam como
  `â€“`, `âœ•`, `â–¶ Play Game`, `ðŸ† Achievements`, `View all 54 â†’`,
  `Â·`, `Ã` (datas e rodapé) e `âœ“` nos prêmios. Layout e catálogo de
  conquistas estavam corretos; só os literais do script quebravam.
- **Causa:** o `bin\launcher.ps1` instalado fora salvo em UTF-8 **sem BOM**.
  O Windows PowerShell 5.1 (usado por `launcher.cmd`) lê arquivos sem BOM na
  página ANSI do sistema, então cada caractere não-ASCII virava mojibake.
  O `tools\package-release.ps1` já exigia BOM no pacote; o build local
  1.9.26 perdeu o BOM ao aplicar só o bump de versão.
- **Correção:** `tools\launcher.ps1` e a instalação local agora ficam em
  UTF-8 com BOM. `tools\dist\launcher.cmd` (e o `launcher.cmd` instalado)
  restauram o BOM antes de abrir o launcher, então o problema não volta se
  um zip/edição futura vier sem BOM. O loop de aplicação de atualizações
  também normaliza `bin\launcher.ps1` depois de copiar o payload, antes do
  restart. O título da janela do `.cmd` deixou de fixar a versão antiga.
- **Validação:** 6 abas (Home, Achievements, Graphics, Controls, Mods,
  Problems) renderizadas na instância real 1.9.26 sem mojibake; SelfTest
  `LAUNCHER_RENDERED_OK`; teste ponta a ponta com `launcher.ps1` sem BOM
  confirmou que `launcher.cmd` apenas com `start … -File` agora repara o
  arquivo e a janela abre correta.

### Corrigido — Classic (Aetos) de volta ao binário do Aetos

- **Sintoma:** depois do primeiro teste do modo nativo, o Classic passou a
  abrir com a identidade da Tequila (`Americas | larp ...`, splash e teclas
  do renderizador nativo) em vez do HLE do Aetos.
- **Causa:** o `bin\larp.exe` instalado havia sido trocado por um binário
  `larp.exe` de uma worktree de pesquisa da Tequila (14.841.600 B,
  `sha256 7FBBC05F…`, 19h46 de 26/12), não pelo `larp.exe` do Aetos. O
  `launch.ps1`, o launcher, `options.ini`, `settings.ini` e as conquistas
  não foram alterados pelo teste do nativo.
- **Correção:** restaurado o Aetos 1.9.25 genuíno a partir do backup
  `bin\larp.exe.bak-before-1.9.26-20261226` (14.523.392 B,
  `sha256 833F0D43…`); título voltou a `Americas | Aetos 60 fps…` e o F9
  compacto/expandido do Aetos voltou a aparecer. Em seguida o `larp.exe`
  1.9.26 foi reconstruído do repositório (`cargo build --release -p larp`,
  `RUSTFLAGS=-C target-cpu=x86-64-v3`, `AETOS_VERSION=1.9.26`) e instalado
  em `bin\larp.exe`; o backup 1.9.25 continua ao lado
  (`bin\larp.exe.bak-1.9.25-genuine`).

### Sistema 3 — Native PC (Tequila) [beta, opt-in]

- **O que entra:** renderizador nativo de PC da
  [recompdev/tequila](https://github.com/recompdev/tequila) `v0.7.1`
  (commit base `2dc2158901de419991d1d2c8ff8d1de4b51bab73`), construído do
  zero para este ambiente: `bin\tequila.exe` (host raiz) + `bin\native\`
  (`tequila_native.dll`, `tequila-native.exe`) + `D3D12\D3D12Core.dll`
  (Agility SDK 1.620.2, já usado pelo Aetos) + licenças/atribuições em
  `licenses\tequila\`.
- **Launcher:** novo seletor **Render engine** na Home →
  `Classic (Aetos)` (padrão, `bin\larp.exe`) ou
  `Native PC - System 3 (beta)` (`bin\tequila.exe`), salvo em `options.ini`
  como `engine = classic|native`. `launch.ps1` ganhou a chave `engine`
  (validada), pré-voo com `tequila.exe native-card`, mapeamento de pasta do
  jogo/`data`/`cache`/upscalers/logs e **fallback automático para Classic**
  quando o pré-voo falha. Se o host nativo falhar depois do pré-voo, a
  execução sai com o código dele (não há segundo fallback).
- **Identidade Aetos no modo nativo — companion F9/F10:** o launcher sobe
  também `bin\launcher.ps1 -Companion` junto com o host nativo. A janela do
  jogo é renomeada para `Americas · AETOS Native PC — System 3` com o ícone
  do Aetos; **F10** mostra/esconde o Aetos Launcher real (as mesmas 6 abas,
  Save, backup e conquistas; os botões viram **Voltar ao jogo (F10)**) e
  **F9** alterna o HUD Aetos Compacto/Expandido (fps, ms, draws, RAM/VRAM,
  longest frame) alimentado por `logs\tequila-native.log`. O `F9`/`F10` do
  overlay interno da Tequila não abre enquanto o companion detém os atalhos
  globais (`RegisterHotKey`); estado em `logs\companion.log`. O `launch.ps1`
  ainda passa `frame_rate` → `LARP_FRAME_RATE`, `darner_mouse` → `LARP_MNK`
  e sincroniza as 20 teclas de `bindings.ini` com `bin\native\bindings.ini`.
  Detalhes e limites (F10 é janela WPF por cima do jogo; mods do launcher
  ainda não são traduzidos para o leitor nativo) em
  `docs/sistema-3-native-pc.md`.
- **Patch AMD/RDNA 2:** `docs/patches/tequila-amd-rdna2.patch` (2 arquivos,
  +43/−15) — o fallback de memória compartilhada que a Tequila já tinha via
  `LARP_PC_RENDER_SHARED=1` passa a ser automático em AMD (`0x1002`) quando
  o Windows/driver não oferece memória in-place (Resizable BAR desligado,
  outro Windows, ou `LARP_PC_RENDER_GPU_UPLOAD=0` forçando o teste); é o
  renderizador (`cvv.rs`) que deixa de exigir in-place, enquanto o
  `native-card` (`card.rs`) continua consultando os recursos reais da placa.
  Nesta RX 6800 XT o `native-card` oficial já passa desde que
  `D3D12\D3D12Core.dll` esteja ao lado do executável (sem a DLL o erro é
  `no card: ... makes no Direct3D 12 device ...`). Em NVIDIA nada muda.
  `LARP_PC_RENDER_SHARED=0` desliga o fallback; não há bypass de bindless,
  tiles, mesh shaders nem ray tracing tier.
- **Primeiro uso:** o host nativo prepara `native\render.pack` (shaders,
  ~1,26 GB) e compila os pipelines D3D12 em `cache\pipelines\pc\` com janela
  de progresso "Tequila" (dezenas de minutos; só na primeira vez). Os
  arquivos gerados não são distribuídos; Classic continua funcionando sem
  eles.
- **Validação:** nesta RX 6800 XT 16 GB (driver 32.0.21045.35002) o
  `native-card` oficial já aceita a placa com `D3D12\D3D12Core.dll` presente,
  e também com `LARP_PC_RENDER_GPU_UPLOAD=0` e com `LARP_PC_RENDER_SHARED=0`;
  com o patch os três casos seguem aceitos. Builds nativo e do host raiz
  (`--features native-pack`), preparação completa da Tequila stock v0.7.1,
  adoção de `render.pack`/cache existentes e execução do host nativo pelo
  launcher foram medidas nesta máquina: preparação stock em 61 min (13m43s +
  ~46,7 min), pack/cache reaproveitados, recompilação nativa do Aetos em
  42,9 min e jogo aberto na tela de seleção de conta a 60,0 fps (24.000
  quadros / 406 s, 0 panics, após mais ~5 min de pipelines sob demanda).
  Números completos e limites em
  `docs/sistema-3-native-pc.md` (seção "Validação").
- **Limites conhecidos:** beta; validado apenas em RX 6800 XT 16 GB / driver
  32.0.21045.35002 / Windows 11. O fallback compartilhado pode ser mais lento
  que memória in-place (Resizable BAR). O patch não garante desempenho nem
  funcionamento em outras placas. O launcher limpa variáveis `LARP_*` ao
  iniciar o host nativo, então overrides de diagnóstico (`LARP_PC_RENDER_*`)
  valem ao executar `tequila.exe` diretamente.
- **Limites do companion:** o F10 é uma janela WPF sobre o jogo (não é
  desenhado dentro do swapchain D3D12 nativo); a preparação/splash e os
  créditos iniciais continuam sendo os da Tequila; o HUD de conquistas
  dentro do jogo não aparece no renderizador nativo (a aba Achievements do
  F10 funciona); e os mods ativados no launcher (`mods.ini` + `mods\`) ainda
  não são entregues ao carregador nativo (o Classic continua igual).
- **Documentação:** [docs/sistema-3-native-pc.md](docs/sistema-3-native-pc.md)
  (arquitetura, arquivos, primeiro uso, cache/disco, patch, rebuild, logs,
  troubleshooting e rollback).

## [1.9.25] – 2026-12-25

Follow-up de áudio da 1.9.24: restaura o pós-processamento de telefones,
rádios e alto-falantes sem trazer a estática de volta.

- **Causa:** a convolução particionada herdada (FFT 2048) não fazia
  overlap-save e descartava o Nyquist; os "efeitos simulados" anteriores
  tentavam compensar colocando o IR na segunda metade do FFT, o que não
  produz uma convolução causal e gerava estalos (pior em ligações, IR curto
  e forte).
- **Correção:** overlap-save real no `ConvolutionState`, tratamento
  separado de DC/Nyquist no espectro empacotado e reconstrução do IR
  simulado na primeira metade. O caminho simulado (`LARP_DSP_SIM`, ligado
  por padrão com `audio_reverb=off`) mantém o efeito dos telefones/rádios e
  evita a cópia seca duplicada. Detalhes e métricas em
  [`docs/audio-efeitos-simulados-1.9.25.md`](docs/audio-efeitos-simulados-1.9.25.md).
- **Validação:** 128 testes de `larp-hle` passando; jogo rodou sem underrun
  nem crash; usuário confirmou o áudio bom em ligação.

## [1.9.24] – 2026-12-24

Corrige os engasgos e microstutterings (visual + áudio simultâneos) identificados no `play.log` da `1.9.23` (morte permanente do pacer XeMFG após pausas/alt-tab, sobresuscrição de CPU pelo DirectStorage shield, paginação do heap de áudio APU e travamentos de `pipeline_wait=full`) e o áudio picotado/estática em baixo FPS. Zero recompilação de shaders.

### Causa raiz do áudio (investigação de 24/12/2026)

O sintoma de áudio tinha **duas causas somadas**; a investigação completa, com
capturas e números antes/depois, está em [`docs/audio-stuttering-1.9.24.md`](docs/audio-stuttering-1.9.24.md).

- **Estática:** o reverb por convolução do DSP (`chad.dll`/`dsp.rs`) estava
  ligado por padrão e produzia estática audível. Desligá-lo pelo caminho antigo
  (`LARP_DSP_CONVOLVE=0`) apenas zerava a saída — telefone/TV/vozes do mundo
  ficavam mudos. A sanitização de NaN/Inf no `dsp.rs` (porte da Victory Bogdy,
  upstream #5132) foi mantida, mas ficou comprovado que **não era suficiente**:
  com `dsp_bad=0` a estática continuou com o reverb ligado.
- **Cortes de ~10 ms em cenas pesadas:** em gameplay a ~20–27 FPS a saída do
  host tinha rajadas exatas de 480 frames estéreo (10 ms a 48 kHz) de zeros
  digitais — até 9,5% dos samples a 20,6 FPS. **Não era underrun do anel XMA**:
  `under_events=0`, o anel ficava quase sempre cheio (23/23 blocos) e o maior
  run de zeros lido do anel era curto demais (< 960 amostras i16) para explicar
  os 480 frames zerados na saída. Os zeros surgem depois do anel, no
  mixer do título/XAudio2/WASAPI. Em menu (FPS alto) não houve nenhum run; a
  26,8 FPS a captura final teve apenas 1 run de 10 ms em 20 s (0,05% dos
  samples), contra 154 runs a 20,6 FPS. O decoder `opus-pure` anterior também
  divergia da referência (a Victory usa libopus 1.5.2); o libopus foi portado,
  mas sozinho não eliminou os cortes (dry run 1 ainda os tinha a 20,6 FPS).
- **O que resolveu:** `libopus 1.5.2` (fonte oficial em `third-party/opus-1.5.2`
  + wrapper `crates/aetos-opus`, com `opus-pure` como fallback A/B) +
  **dry bypass real** no DSP (sinal seco com rampa de ganho, em vez de silêncio)
  + `audio_reverb = off` como padrão no launcher. O usuário validou em gameplay:
  estática eliminada e cortes não mais perceptíveis; a captura final teve
  1 run de 10 ms em 20 s a 26,8 FPS. **Limitação:** a 20,6 FPS (dry run 1)
  ainda havia cortes; não se pode afirmar eliminação em cargas extremas
  (< ~20 FPS/stalls de shader/I/O), e o ponto exato no mixer do título onde os
  10 ms são zerados não é observável no código aberto. O pipeline gráfico e o
  tamanho de buffer/latência (lead 120 ms, hold 150 ms) não foram alterados;
  não houve ganho de FPS atribuível à correção de áudio.

### Fixed
- **Áudio: estática do reverb e cortes em baixo FPS (`crates/aetos-opus/`, `crates/larp-hle/src/modules/apu.rs`, `dsp.rs`, `audio.rs`, `tools/dist/bin/launch.ps1`):** reverb por convolução passa a ser **opt-in** (`audio_reverb=on`; padrão `off`) e, quando desligado, o DSP faz **dry bypass** audível com ganho automático limitado a +12 dB (telefone/TV/vozes não ficam mais mudos). Novo caminho `libopus 1.5.2` como decoder Opus padrão (`LARP_OPUS=pure` restaura o antigo). Sanitização de entradas não finitas no DSP permanece ligada por padrão (`LARP_DSP_SANITIZE=0` desativa para A/B). Telemetria de underruns/anel/jitter/runs de zero fica disponível por `LARP_AUDIO_STATS=<ms>`, desligada por padrão e fora do hot path de log. Detalhes e evidências em [`docs/audio-stuttering-1.9.24.md`](docs/audio-stuttering-1.9.24.md).
- **Pacer XeMFG 4x não morre mais após pausas/alt-tab nem preempciona o áudio (`crates/larp-gpu/src/xefg/pacer.rs`):** timeout do watchdog elevado de `150 ms` para `500 ms`; ao disparar em uma pausa/carregamento longo, libera os gates travados e reinicia o relógio do pacer em vez de desativá-lo permanentemente pelo resto da sessão (`owner.failed = true`). Prioridade da `meter_thread` ajustada de `THREAD_PRIORITY_TIME_CRITICAL` para `THREAD_PRIORITY_HIGHEST` para nunca preempcionar threads de áudio `MMCSS Pro Audio`.
- **Fim da sobresuscrição de CPU no DirectStorage (`crates/larp-hle/src/modules/dstorage.rs`):** teto padrão de workers ajustado para metade das threads lógicas (`4..=8`, 8 no Ryzen 7 5700X em vez de 12) e `LARP_DSTORAGE_SHIELD` limitado a no máximo 2 workers simultâneos com guarda RAII (`ShieldGuard`), evitando que rajadas de descompressão sufoquem o render e o mixer de áudio.
- **Heap de áudio APU residente em RAM (`crates/larp-hle/src/modules/audio.rs`):** `LARP_AUDIO_LOCK` (`VirtualLock` até 1 GiB) ativado por padrão em PCs com ≥ 24 GB RAM (`LARP_AUDIO_LOCK=0` desativa), evitando hard page faults e estalos no áudio em sessões longas.
- **`pipeline_wait = 4` em `options.ini`:** elimina travamentos síncronos de 100–442 ms durante compilação pontual de PSOs em gameplay.

## [1.9.23] – 2026-12-23

Porte focado em AMD das melhorias da **VIctory Bogdy V2.7.0** e da **VODKA v0.9.0/v0.9.1**, correção de áudio em baixo FPS, preset **PS5 Pro** e documentação do protocolo oficial de benchmark (**Shakedown VI**).

### Added
- **Conjunto de shaders AMD (`shaders/replace-amd/` + 23 novos shaders em `shaders/replace/`):** portados os 87 shaders otimizados para AMD da VIctory Bogdy V2.7.0 (incluindo `RAY_FLAG_SKIP_PROCEDURAL_PRIMITIVES` nos ray-queries e otimizações RDNA) com seleção automática em GPUs AMD (`shader_replace.rs` + `build.rs`; `LARP_AMD_SHADER_REPLACE=0` desativa).
- **Preset PS5 Pro no Launcher (`tools/launcher.ps1`):** aplica `Series X` + overrides de detalhe curados da VODKA v0.9.1 adaptados para AMD (preservando FSR/XeSS).
- **Protocolo oficial de benchmark (`docs/benchmarking.md`):** documenta o **Shakedown VI** (`Scene Benchmark | Quick`) e a pasta `C:\Users\Apollo\Documents\ShakedownVI\results`.

### Changed / Performance
- **Streaming DirectStorage mais rápido dirigindo (`crates/larp-hle/src/modules/dstorage.rs`):** drenagem FIFO nas filas realtime classe 3 + escape imediato para leituras síncronas consultadas (`LARP_DSTORAGE_BARRIER_PRIO`, padrão ON), worker shield (`LARP_DSTORAGE_SHIELD`, padrão ON) e staging elevado para `256 MiB` em sistemas com ≥ 24 GB RAM.
- **Menos overhead de barreiras, VRAM e CPU (`crates/larp-gpu` / `crates/larp-hle`):**
  - `CONST_BARRIER_MERGE` em `host.rs::card_constants_at` (fusão de `ToCopy` + `UAV` em uma única chamada `ResourceBarrier` e omissão de `PIXEL_SHADER_RESOURCE` em compute lists).
  - `TEX_KEEP_HOT` em `mips.rs` (prioriza descarte de texturas nunca reutilizadas antes de texturas quentes) + `KEPT_CEILING_BELOW` elevado de `14 GiB` para `16 GiB` (evita salto para `u64::MAX` em placas de 16 GB).
  - `LARP_HEAP_SPARE_SECS` ajustado de `30 s` para `10 s` em `heaps.rs` (liberação assíncrona via `larp-reaper`).
  - Polling ocioso do SDL reduzido de `1 ms` para `16 ms` quando nenhum controle está conectado (`sdl.rs`).
  - Barreira noturna AMD (`LARP_AMD_NIGHT_BARRIER=1`) disponível como opt-in em `draw.rs`/`barriers.rs`.

### Fixed
- **Áudio picotando/crackling em baixo FPS (`crates/larp-hle/src/modules/audio.rs`, `dsp.rs`):** `decode_tuned` não inicia nem expira `dry_since` enquanto ainda houver blocos em `voice.pcm` (`lead_ms=120`), `LARP_XMA_HOLD_MS` padrão elevado de `50 ms` para `150 ms`, e thread do mixer do título promovida com `MMCSS Pro Audio` + `THREAD_PRIORITY_HIGHEST`.
- **`draw_scale` restaurado após inicialização do mundo (`apps/larp/src/hooks.rs`, `crates/larp-game/src/hooks.rs`, `crates/larp-hle/src/settings.rs`):** porte da VODKA `95f17e2f` (`lod_init` / `world_lod`) para impedir que o jogo sobrescreva `draw_scale` para `100%` no boot.
- **Sobreposição parcial de aliases `heapfeed` (`crates/larp-gpu/src/barriers.rs`, `heapfeed.rs`):** `resolve_buffer` agora visita `for_each_element_alias` via `heapfeed::fed_shadow()` em qualquer sobreposição com o `heapfeed`.

## [1.9.22] – 2026-12-21

Corrige as quedas rápidas e frequentes de FPS identificadas no `play.log` da `1.9.21` (explosão de 4,5× nas barreiras `global` e oscilação de contrapressão no pacer XeMFG 4x), e porta o PR #5190 do `skuza-oss/vodka`. Sem alterações em `crates/larp-shader/` ou `shaders/replace/` (zero recompilação de shaders).

### Fixed
- **Barreiras `global` de 662/f → narrow buffer barriers (`crates/larp-gpu/src/shadow.rs`, `crates/larp-gpu/src/barriers.rs`):** `Shadow::fed_copy` (`heapfeed`) cria aliases `on_element` em `lines.made` (tipicamente 1–3 buffers), e o antigo `has_element_aliases()` fazia TODA barreira de buffer que tocava o `heapfeed` (650–950/f) cair para `D3D12_GLOBAL_BARRIER` (vs. 148/f na `1.9.10`), drenando os 72 CUs da RX 6800 XT. Agora `for_each_element_alias` inclui diretamente o buffer principal e seus aliases (até limite de segurança de 8) em `D3D12_BUFFER_BARRIER` direcionadas.
- **Oscilação de backpressure do XeMFG 4x (`crates/larp-gpu/src/xefg/pacer.rs`):** `late_boost` podia subir até `3,77 ms` e `cushion target` até `37,5 ms` (`0.50 * batch_ns`), saturando a swap chain de 8 buffers e alternando frames de `3 ms` e `128 ms` (`hitches` 13 → 86 em 40 s). Limitado `late_boost` a `min(8% batch, 2,0 ms)`, teto do cushion em 3x–6x FG a `min(30% batch, 20 ms)`, e decaimento de `late_boost` durante tempestades de hitch.

### Added
- **Porte de `skuza-oss/vodka` PR #5190 (`apps/larp/src/aim_selection.rs`):** limita a margem temporária e escala de seleção de cena ao mirar e durante o retorno do zoom de 35° (até 400 ms ou recuperação nativa), evitando picos de streaming e frame time.

## [1.9.21] – 2026-12-21

Porta 5 controles ao vivo de gameplay e desempenho do `skuza-oss/vodka` (build `1.0.2.1`), acessíveis no menu **F10** (`Picture`), `settings.ini` e **Launcher**, sem alterar `crates/larp-shader/` nem `shaders/replace/`.

### Added
- **`first_person_fov` (`apps/larp/src/first_person_fov.rs`):** FOV horizontal base em primeira pessoa (70°–120° em 16:9, preservando o zoom).
- **`crowd_density` (`0%–150%`, `crates/larp-hle/src/population.rs` + hooks em `apps/larp/src/hooks.rs`):** escala densidade de pedestres e cenários ao vivo para aliviar CPU/draws em ruas densas.
- **`traffic_density` (`0%–150%`):** escala densidade de veículos rodando e estacionados ao vivo.
- **`draw_scale` (`20%–150%`, `crates/larp-hle/src/settings.rs`):** escala `lod_scale`, `grass_lod` e `small_cull_threshold` ao vivo para reduzir draw calls.
- **`rain_fix` (`apps/larp/src/weather.rs` + `apps/larp/src/rain.rs`):** correção dinâmica de chuva e progressão climática com toggle ao vivo no F10 (missões e cutscenes preservadas).

## [1.9.20] – 2026-12-21

Porta a remoção completa de vinheta do `skuza-oss/vodka` (commit `16cf2f16`, originado de Darner v2026.12.04.01 / VIda / ZiZc3 VI-Patch), configurável pelo menu F10, `settings.ini`, variáveis de ambiente e Launcher.

### Added
- **`vignette` (`LARP_VIGNETTE=0` / `settings.ini` `vignette = off`):** remove a vinheta fixa nos cantos da tela em `PS_Composite*` e `PS_LateComposite` (`crates/larp-shader/src/emit/postfx.rs`), ignorando automaticamente o replacement pré-compilado (`7c649c422f6208e4`) quando o efeito é removido e isolando a chave do cache de shaders apenas para os programas modificados.
- **`aim_vignette` (`LARP_AIM_VIGNETTE=0` / `settings.ini` `aim_vignette = off`):** patch seguro `jne -> jmp` em `SPOTMETER_aiming` (`title+0x49_6aaf`) e `SPOTMETER_fast` (`title+0x49_6b47`) na build `1.0.2.1` para remover o escurecimento/vinheta dinâmica ao mirar ou dirigir em alta velocidade.
- Controles **Vignette** e **Aim/speed vignette** adicionados no menu F10 (`Picture`) e no Launcher (`tools/launcher.ps1`).

### Note
- Como `crates/larp-shader/` recebeu o módulo `emit/postfx.rs`, o primeiro boot da `1.9.20` recompilará o cache de shaders uma única vez. Os padrões (`on`) preservam 100% do visual original.

## [1.9.19] – 2026-12-21

Corrige a regressão de FPS da `1.9.16–1.9.18` (`~17,7 FPS` vs `~24,0–24,5 FPS` na `1.9.10` com a mesma cena e configurações), restaurando a fila de hardware `D3D12_COMMAND_LIST_TYPE_COMPUTE` da `1.9.9/1.9.10` mesmo com `async_compute = off`. Não altera `crates/larp-shader/` nem `shaders/replace/` (0% recompilação de shaders).

### Fixed
- **Restaurada a fila de hardware `D3D12_COMMAND_LIST_TYPE_COMPUTE` do host (`tools/dist/bin/launch.ps1`):** desde a `1.9.16`, `async_compute = off` definia `AETOS_ASYNC_COMPUTE=0` junto com `LARP_SUBRENDER_WORKERS=8`, desligando não apenas o async compute interno do título, mas também a fila `COMPUTE` de hardware nos ACEs da RX 6800 XT (rebaixando as 4 compute queues do jogo para uma fila `DIRECT` serializada). Agora:
  - `off` (padrão): `8` workers estáveis + `AETOS_ASYNC_COMPUTE=1` (baseline validado da `1.9.9/1.9.10`, sem os 16 warnings de value wait não atendidos na fila compute e sem os picos de `XeLL waited` de `20–32 ms`).
  - `on`: `5` workers (async compute interno do título ligado) + `AETOS_ASYNC_COMPUTE=1`.
  - `direct`: novo fallback diagnóstico (`8` workers + `AETOS_ASYNC_COMPUTE=0`, forçando fila `DIRECT`).
- **Limpeza de variáveis `AETOS_*` no launcher (`tools/dist/bin/launch.ps1`):** evita vazamento de flags `AETOS_*` do ambiente do shell.

### Kept
- Todas as correções de VRAM da `1.9.17` (`KEPT_CEILING_BELOW = 14 GiB`, trim contínuo, guard responsivo com recuperação `2 → 1 → 0`, liberação de heaps vazios sob pressão).
- Todas as otimizações seguras do Vodka v0.8.0 + PR #3431 da `1.9.18` (`watch.rs`, `dstorage.rs`, `mips.rs`).
- `LARP_SHADER_OPT=0x1FF` inalterado (cache de shaders 100% reaproveitado).

### Validation
- `git diff aetos-1.9.10..HEAD -- crates/larp-shader shaders/replace` vazio.
- Validação de sintaxe PowerShell (`launch.ps1` e `launcher.ps1` com BOM UTF-8).
- `cargo test --workspace` e `cargo build --release -p larp`.

## [1.9.18] – 2026-12-21

Remove todos os resíduos experimentais do PengVIn, reverte o ajuste de `4 MiB` committed no `shim.cpp` (que dobrou o `avg_prep` na `1.9.17`) e porta otimizações seguras de CPU e streaming do `skuza-oss/vodka` (v0.8.0 e PR #3431). Não altera `crates/larp-shader/` nem `shaders/replace/` (0% recompilação de shaders).

### Removed / Reverted
- **Resíduos do PengVIn revertidos para `aetos-1.9.10`:** removidos `apps/larp/src/native_jobs.rs`, hook `GateStore` (`apps/larp/src/hooks.rs`), rastreamento `DirtyStages` por draw (`barriers.rs`, `draw.rs`, `list.rs`, `host.rs`, `rt.rs`, `query.rs`, `hudless.rs`, `indirect.rs`, `queue.rs`) e loader `.w64.dxil` dormente (`shader_replace.rs`, `apps/larp/build.rs`). Mantido o dreno seguro de `early_uploads` em `Host::submit`.
- **`crates/larp-gpu/d3d12ma/shim.cpp` restaurado para `aetos-1.9.10`:** remove o limiar `4 MiB` committed que elevou `avg_prep` de `2,6–3,7 ms` para `5,1–10,3 ms/frame` na `1.9.17`.

### Added (Vodka v0.8.0 + PR #3431)
- **Slots lock-free por thread em `watch.rs` (PR `skuza-oss/vodka#3431`):** leituras em memória do título (`title_memory_reading` / `title_memory_reading_now`) publicam em 64 slots alinhados a 128 bytes sem travar o mutex global `SPANS` enquanto não há remap ativo.
- **Leitura direta de arquivos não-comprimidos em buffers de mip (`dstorage.rs`, commit `7971c019`):** evita alocação e cópia extra via bounce `Vec` em destinos `Destination::Buffer`.
- **Máscaras de mip inline por slice + detile único de mip0 para CPU (`mips.rs`, commits `a39824e1` e `3377e4e9`):** substitui `BTreeSet<(u32, u32)>` por `PieceMasks` inline `[u16; 4]` (zero alocação no heap para texturas com até 4 slices) e detila mip0 legível por CPU em uma única passada.

### Kept
- Correções de VRAM da `1.9.17` (`KEPT_CEILING_BELOW = 14 GiB`, trim contínuo sob pressão/guard, VRAM guard mais responsivo com recuperação gradual `2 → 1 → 0`, liberação de heaps vazios sob pressão em `heaps.rs` e nível real no HUD F9).
- Pacer XeSS FG e `async_compute = off` por padrão.

### Validation
- `git diff crates/larp-shader/ shaders/replace/` vazio (cache de shaders 100% preservado).
- `cargo test --workspace` e `cargo build --release -p larp`.

## [1.9.17] – 2026-12-21

Corrige o estouro rápido de VRAM e a queda abrupta para ~8–10 FPS observada na `1.9.16` (`12.543 MB` / `budget=12.299 MB`, `heaps' free space = 1,5 GB`, `shared = 723–915 MB`). Não altera `crates/larp-shader/` nem `shaders/replace/`, preservando 100% da fidelidade visual e do cache de shaders existente.

### Fixed
- **Degrau de `kept_limit()` elevado de 11 GiB para 14 GiB (`crates/larp-gpu/src/mips.rs`):** na `1.9.16`, quando o orçamento DXGI subiu para `12.094–12.300 MB` (`target = 11.339–11.531 MB >= 11 GiB`), o cache `kept_mips` deixou de ser limitado em `~460 MB` e saltou para `u64::MAX` (`986 MB`, elevando `texheaps_mb` para `2.368 MB` contra `1.648–1.968 MB` na `1.9.10`). Com `KEPT_CEILING_BELOW = 14 GiB`, placas de 8–16 GB mantêm o cache contido em `128–512 MiB` sem perder qualidade visual.
- **Trim contínuo e imediato em pressão de VRAM (`crates/larp-gpu/src/mips.rs`):** `Store::trim()` agora checa `take_emergency_trim() || vram_guard_active()` *antes* do retorno rápido do mesmo frame (`self.looked == Some(frame)`), mantém `limit = 0` enquanto o VRAM guard estiver ativo e limpa o cache `kept_mips` proativamente sempre que `f.used >= f.target()`.
- **VRAM guard mais responsivo e recuperação gradual (`crates/larp-gpu/src/cardmem.rs`):** margem antecipada de `256 MiB` para `512 MiB`, engajamento em `2 s` (em vez de `3 s`), escalada para `-2` bandas em `4 s` (ou imediata acima de `budget + 128 MiB`), e recuperação gradual `2 → 1 → 0` (`15 s` por degrau). Adiciona `vram_guard_level()` e `under_pressure()`.
- **Menos fragmentação de blocos 16 MiB no D3D12MA (`crates/larp-gpu/d3d12ma/shim.cpp`):** texturas streaming não-RT `> 4 MiB` (com bloco padrão de `16 MiB`) passam a ser alocadas como committed, devolvendo 100% da VRAM imediatamente ao liberar em vez de prender blocos inteiros de `16 MiB` em `heaps' free space`.
- **Liberação de heaps vazios sob pressão (`crates/larp-gpu/src/heaps.rs`):** `put_back()` e `second()` deixam de reter heaps sobressalentes vazios (`Card`, `Brief`, `Zeroed`) por 30 s enquanto `cardmem::under_pressure()` estiver ativo.
- **HUD F9 exibe o nível real do VRAM guard (`crates/larp-gpu/src/overlay/perf.rs`):** mostra `active (-2 mip bands)` quando `auto_drop == 2` em vez de fixar `active (-1 mip band)`.

### Validation
- Cache de shaders e `shaders/replace/` inalterados (`git diff crates/larp-shader/ shaders/replace/` vazio).
- `cargo test --workspace` e `cargo build --release -p larp`.

## [1.9.16] – 2026-12-21

Restaura 100% da fidelidade visual e do desempenho base da `1.9.10`/`1.9.11` (reaproveitando o cache de shaders existente), mantendo todas as correções seguras de crash e otimizações de CPU.

### Fixed / Restored
- **Fidelidade visual e cache da `1.9.11` restaurados:** revertidos `crates/larp-shader/`, `crates/larp-gpu/src/pipeline.rs`, `crates/larp-gpu/src/pipeline/host.rs` e `shaders/replace/` (86 shaders originais, 0 `.w64.dxil`) para `aetos-1.9.11` com `LARP_SHADER_OPT=0x1FF` (sem `DEAD_VGPR`, sem `MeshOutputPruning`, sem promoção `replace-pr1029` / `.w64.dxil`). Corrige manchas laranja/marrom de SSS na pele, exposição estourada, artefatos/sparkles roxos e cabelo esticado.
- **`AETOS_NARROW_BARRIERS` voltou para ON por padrão** (`AETOS_NARROW_BARRIERS=0` desativa): elimina as ~7.501 barreiras globais GPU-wide/frame medidas na `1.9.15`, restaurando o caminho narrowed da `1.9.10` (`narrow=5037–7024`, `global=80–118`).
- **`AETOS_BARRIER_PRUNE` (`DirtyStages`) voltou para OFF/opt-in** (`AETOS_BARRIER_PRUNE=1` ativa).
- **`async_compute = off` por padrão** (`launch.ps1` e `options.ini`): restaura 8 subrender workers e elimina os `~50 ms/frame` de `q_wait=c` entre filas na RX 6800 XT.

### Kept
- Correção do self-deadlock de telemetria de VRAM (`mips::kept_bytes()` lock-free `AtomicU64` + unlock em `cardmem::look()`).
- Drenagem de `early_uploads` em `Host::submit`.
- Hook `GateStore` (`0x44_B6B0`, 7 bytes) com despertar instantâneo via `Condvar`.
- 4 `native_jobs` AVX2/FMA/POPCNT (`index_lookup`, `release_dependencies`, `recycle_buckets`, `sphere_select`).
- Correções de sanitização compute-list da `1.9.15` (dormentes quando `async_compute = off`) e suporte dual-variant `.w64.dxil` em `shader_replace.rs`/`build.rs` (dormente sem arquivos `.w64.dxil`).
- Pacer XeSS FG e VRAM guard da `1.9.11`.

### Validation
- `cargo test --workspace`: 0 falhas em todas as crates e doc-tests (`larp-shader` 62/62, `translation-manifest.txt` compatível sem avisos).
- `target/shader-replace/`: `base=86`, `w64=0`, `views=64`, `interface=5`.

## [1.9.15] – 2026-12-21

Hotfix para o crash `0x80004005` (`a host command list did not close`) no fim do loading com Hardware Async Compute (`D3D12_COMMAND_LIST_TYPE_COMPUTE`). Não altera `larp-shader`, preservando 100% do cache de shaders.

### Fixed
- **`rt.rs::global_barrier` (7 chamadas):** sanitiza `D3D12_BARRIER_SYNC_ALL_SHADING` / `D3D12_BARRIER_SYNC_PIXEL_SHADING` via `barriers::sanitize_compute_global_parts` antes de emitir `list7.Barrier` em listas `D3D12_COMMAND_LIST_TYPE_COMPUTE`.
- **`host.rs::prelude`:** substitui `D3D12_RESOURCE_STATE_GENERIC_READ` por `VERTEX_AND_CONSTANT_BUFFER | NON_PIXEL_SHADER_RESOURCE | INDIRECT_ARGUMENT | COPY_SOURCE` em listas compute.
- **`host.rs::card_read`:** omite `D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE` ao transicionar o buffer de constantes em listas compute.
- **`draw.rs`:** adiciona guard `if list.is_compute() { return; }` em `State::set_again`, `viewports`, `scissors`, `blend_factor`, `stencil_ref` e `depth_bounds`.
- **`HostList::close`:** agora inclui `compute=<bool>` na mensagem de erro caso algum `Close()` falhe.

### Validation
- `cargo test --workspace`: 0 falhas em todas as crates e doc-tests, incluindo o teste real D3D12 `real_d3d12_compute_command_list_closes_with_sanitized_barriers` com os 7 padrões de `rt::global_barrier` e as transições legadas de `prelude` e `card_read` na RX 6800 XT.

## [1.9.14] – 2026-12-21

Hotfix crítico para o congelamento da compilação de pipelines na 1.9.13 e correção do hook `GateStore`.

### Fixed
- **Panic em `remap_mesh_sig_ids` matando os 16 workers `larp-pipelines-*` (`bitcode.rs:429`):** após `opt::drop_unused_functions()` encolher `self.funcs`, `Module::remap_mesh_sig_ids` (usado por `MeshOutputPruning`) percorria todo `self.insts`, incluindo instruções mortas já removidas dos blocos com índices de função obsoletos (`index out of bounds: the len is 14 but the index is 14`). Agora percorre apenas instruções vivas em `self.blocks` com checagem segura via `.get(...)` e `usize::try_from`.
- **Hook `GateStore` recusado (`0x44_B6B0`):** `entry` em `crates/larp-game/src/hooks.rs` foi reduzido de 23 bytes (acima do limite de 19 bytes de `larp_loader::detour` e contendo `jz +10`) para apenas a primeira instrução completa (`mov rax, [rip+0x0719bf19]`, 7 bytes, `rip_relative: &[3]`), ativando o despertar imediato via `Condvar`.

### Validation
- `cargo test --workspace`: 0 falhas em todas as crates e doc-tests (incluindo o novo teste de regressão `remap_mesh_sig_ids_skips_dead_insts_with_stale_func_indices`; `larp-shader` 65/65).

## [1.9.13] – 2026-12-21

Promoção do conjunto completo de 94 shaders HLSL SM 6.6 de substituição (`replace-pr1029`) para o caminho padrão `shader-replace/`, motor dual-variant `.w64.dxil` com seleção automática de Wave64 para RDNA 2+ e 6 upgrades nativos `AETOS_WAVE64`.

### Changed / Performance
- **94 shaders HLSL SM 6.6 promovidos para `shaders/replace/`:** inclui os 8 novos shaders de alto impacto (`2dc364df5d3278b8` Screen-Space Radiance Probe GI, `940c2635dc1312f4` GI SSS/translucent, `34fb51b8a0312e82` Temporal GI Reprojection, `f0c91b4d2578f5bf` `CS_GenerateMaterialMasks`, `0908c3a85098c08c` `CS_CloudDensityField`, `2d0cace65bc05bb2` `PS_HairStrandVBuffer`, `eae3498e6553afa8` `CS_WriteRasterClassificationResults` count pass, `0aa7934094794dbf` `CS_FormulaOperation`), além de `ray_safe.hlsli` (proteção NaN/inf em `RayQuery`), `float16_t` nativo em 85 shaders e a reescrita estruturada 4,4× menor de `191ecaed66eea3b1` (`CS_ShadowRenderTiledCascades`, ~89 KB HLSL / ~40 KB DXIL).
- **Motor dual-variant `.w64.dxil` (`shader_replace.rs` + `apps/larp/build.rs`):** compila automaticamente `<hash>.<stage>.w64.dxil` com `-DAETOS_WAVE64=1` quando o fonte referencia `AETOS_WAVE64`, herdando `.views` e `.interface` do shader base. Em runtime, seleciona `.w64.dxil` quando `host_max_wave() >= 64` (AMD RDNA 2+) e mantém o `.dxil` Wave32-safe em GPUs Wave32 (NVIDIA/Intel ou `wave_lanes = 32`).
- **6 upgrades RDNA 2 `AETOS_WAVE64` verificados:**
  - `191ecaed66eea3b1.compute.hlsl` (`CS_ShadowRenderTiledCascades`, 256 threads): `groupshared wave_flags[8]` e 2 barreiras substituídos por `WaveActiveAnyTrue` (`barriers=0`, `addrspace(3)=0`).
  - `c44697c4f620d86e.compute.hlsl` (`DeferredGather_Mixed`) e `be1e7049f0bd75d0.compute.hlsl` (`DeferredGather_Shared`): removem `groupshared uint _50[1]`, barreira e `InterlockedAdd`, rodando diretamente em `[WaveSize(64)]` (`barriers=0`, `addrspace(3)=0`).
  - `f0c91b4d2578f5bf.compute.hlsl` (`CS_GenerateMaterialMasks`, 64 threads), `0908c3a85098c08c.compute.hlsl` (`CS_CloudDensityField`, 4×4×4) e `eae3498e6553afa8.compute.hlsl` (1024 threads): `[WaveSize(64)]` nativo.

### Validation
- `cargo test --workspace`: 0 falhas em todas as crates e doc-tests (incluindo `shader_replace::tests::key_parses_w64_dxil` e `w64_inherits_views_and_interface_when_folder_present`).
- `target/shader-replace/`: `base=94`, `w64=6`, `views=64`, `interface=7`.
- `dxc -dumpbin`: confirmou `; WaveSize=64` nos 6 `.w64.dxil`, e `barriers=0 addrspace3=0` em `191ecaed66eea3b1`, `c44697c4f620d86e`, `be1e7049f0bd75d0`, `f0c91b4d2578f5bf` e `0908c3a85098c08c`.

## [1.9.12] – 2026-12-20

Correção do crash por deadlock de telemetria de VRAM da 1.9.11, correção completa do Async Compute em hardware (`D3D12_COMMAND_LIST_TYPE_COMPUTE`) e porte das principais otimizações portáveis do PengVIn para Windows D3D12.

### Fixed
- **Self-deadlock de VRAM (1.9.11):** `cardmem::look()` (executado com o mutex `MIPS` travado via `Store::trim()`) chamava `mips::kept_bytes()`, que tentava travar `MIPS` novamente na mesma thread a cada 60s ou na primeira transição `OVER BUDGET`, disparando o watchdog de 30s (`0xc0000005` em `+0x23cf683`). `mips::kept_bytes()` agora é lock-free (`AtomicU64`) e `cardmem::look()` libera o mutex `LOOK` antes de `vram_guard_tick`, `mips::kept_bytes()` e logs.
- **`early_uploads` (1.9.9):** `Host::submit` agora drena envios pendentes (`owned_sends_waiting() || heapfeed::queued()`) mesmo quando `early_uploads` já rodou antes do loop de listas, evitando atrasar uploads de `object_written()` para a submissão seguinte.
- **Hardware Async Compute (`0x80004005` no loading):** bitmasks hexadecimais incorretas em `barriers.rs` substituídas pelas constantes oficiais `D3D12_BARRIER_*` da crate `windows`; `sanitize_compute_global` agora revalida `global_takes()`; `ACCESS_RTAS_READ`/`WRITE` excluídos de `D3D12_BUFFER_BARRIER` em buffers não-RTAS; adicionadas proteções para operações graphics-only em compute lists (`twin_out`, `clear_rtv`, `clear_dsv`, `resolve_subresource`, `ResourceBarrier` legado, `record_textures_for` e occlusion queries).

### Changed / Performance
- **Barreiras coalescidas + `DirtyStages` (PengVIn):** `AETOS_NARROW_BARRIERS` agora vem desligado por padrão (opt-in `=1`), preservando o descarte de barreiras puras `Read→Read` e `SYNC_NONE` no caminho coalescido; adicionado rastreador de 6 bits `DirtyStages` por `HostList` (`AETOS_BARRIER_PRUNE`, opt-out `=0`).
- **Async Compute ativado por padrão (`async_compute = on`):** `launch.ps1` e `options.ini` configuram `LARP_SUBRENDER_WORKERS=5` + `AETOS_ASYNC_COMPUTE=1` (mantendo o async compute do jogo ativo dentro dos 12 slots de contexto); `async_compute = off` restaura 8 workers.
- **`GateStore` hook (`0x44_B6B0`, PengVIn):** acorda `larp-value-wait` imediatamente via `Condvar` em escritas de gate na CPU em vez de aguardar o sleep de 100 µs (`AETOS_GATE_HOOK=0` para desativar).
- **4 `native_jobs` AVX2/FMA/POPCNT (PengVIn):** `index_lookup`, `release_dependencies`, `recycle_buckets` e `sphere_select` em `apps/larp/src/native_jobs.rs` com detecção em runtime e verificação de bytes (`AETOS_NATIVE_JOBS=0` para desativar).
- **`MeshOutputPruning` (PengVIn):** extrai `ISG1` do Pixel Shader pareado (ou máscara vazia em PSOs depth-only), omite `storeVertexOutput`/`storePrimitiveOutput` não lidos antes do `opt::DEAD` e compacta `OSG1`/`PSG1` com fallback automático para unpruned (`AETOS_MESH_PRUNE=0` para desativar).
- **`DEAD_VGPR` (`LARP_SHADER_OPT=0x5FF`, bit `0x400`):** omite `select(exec, new, old)` em escritas VGPR cujas lanes inativas são comprovadamente mortas (mesmo bloco, guard igual/mais restrito, sem phis nem ops cross-lane), mantendo `WIDE (0x200)`, `LARP_QUAD_SWIZZLE` e `LARP_NATIVE_BIT_OPS` desligados.
- **`191ecaed66eea3b1.compute.hlsl` (`CS_ShadowRenderTiledCascades`):** atualizado com `[WaveSize(64)]` e `WaveActiveAnyTrue`, eliminando `groupshared wave_flags[8]` e as 3 `GroupMemoryBarrierWithGroupSync()`.

### Validation
- `cargo test --workspace`: 0 falhas em todas as crates e doc-tests, incluindo testes anti-deadlock (`kept_bytes_is_lock_free_while_mips_is_locked`, `look_does_not_deadlock_with_mips_locked`), teste real D3D12 `D3D12_COMMAND_LIST_TYPE_COMPUTE` `list7.Close()`, 4/4 testes AVX2 de `native_jobs` e 64/64 testes de `larp-shader`.
- `191ecaed66eea3b1.compute.dxil`: compilado com DXC `cs_6_6 -O3`; `dxc -dumpbin` confirma `; WaveSize=64`, zero `groupshared`, zero barreiras e zero `RTS0`.

## [1.9.11] – 2026-12-20

Candidata de correção para engasgos com XeSS Frame Generation 4x ativo. A geração de quadros continua habilitada; esta versão ainda precisa de confirmação em uma nova sessão de jogo.

### Fixed
- XeSS FG: o pacer da fila de flip agora reage aos primeiros quadros de cada lote que chegam depois da janela prevista. Cada janela perdida aumenta gradualmente uma reserva de apresentação (`late_boost`), limitada a 20% do período do lote e aplicada somente antes do primeiro quadro do lote seguinte. A reserva é devolvida após 60 primeiros quadros consecutivos no prazo. O intervalo intra-lote não muda. O log de cinco segundos passa a mostrar a reserva e o alvo com ela (`cushion target` / `late boost`) para permitir confirmar o efeito em jogo.
- VRAM: quando o uso já ultrapassa o orçamento reportado pelo DXGI (ou o descarregamento para RAM compartilhada atinge o limite alto), o guard aplica no mesmo tick o alívio que antes podia esperar até três segundos adicionais: descarta o cache de mips mantidos e reduz uma banda de texturas. Aproximar-se do orçamento sem ultrapassá-lo conserva a histerese de três segundos. O log do guard inclui o cache de mips mantido e o nível já aplicado.

### Validation
- `cargo test -p larp-gpu --lib`: 170 testes passaram, 21 ignorados por exigirem GPU/caches offline; nenhum falhou. Novos testes cobrem a histerese do guard e a criação/relaxamento gradual da reserva do pacer.
- Evidência da sessão real de 1.9.10: em ~33 minutos, `late_firsts` e `hitches` subiram durante toda a jogabilidade, antes do único `OVER BUDGET` às 16:40:09; não foi um problema exclusivo do fim da sessão. Ainda não há medição de engasgos ou FPS da build 1.9.11 em jogo.

## [1.9.10] – 2026-12-20

Correção visual do launcher e retorno à base de desempenho validada.

### Fixed
- Launcher: as strings Unicode foram restauradas e o script voltou a ser salvo
  em UTF-8 com BOM. O atalho executa Windows PowerShell 5.1, que sem o BOM lia
  os acentos, o separador `·`, as setas e o troféu como ANSI (texto corrompido
  e botões com largura incorreta). O empacotamento agora recusa um launcher sem
  BOM ou com texto de interface inválido.
- Versão da interface e título do atalho atualizados para 1.9.10.
- F10/F9: o binário 1.9.10 havia sido compilado antes da tag `aetos-1.9.10` e herdava o nome da tag anterior via `git describe`. A versão embutida agora vem de `version.txt`, fonte única verificada pelo empacotamento; o painel no jogo e o launcher passam a informar 1.9.10.

### Changed
- Revertidas as duas otimizações experimentais de cache de barreiras da build
  de teste de 19/12. O teste real em 20/12 mostrou piora: nas amostras pesadas
  comparáveis, a mediana caiu de 29,3 para 24,2 FPS e o custo medido por chamada
  de barreira subiu. A base volta a ser a 1.9.9 sem os caches experimentais.
- A build de teste não foi publicada como release nem mantida instalada.
- Perfil local de 20/12: o log mostrou que o jogo rodava com geração de quadros XeSS 4x, contrariamente ao perfil nativo, e a VRAM chegou a 11951/11924 MB, acionando o VRAM guard e um watchdog de apresentação. O perfil instalado voltou a FSR 4 Quality com geração de quadros desligada; a RAM de vídeo agora tem margem para não acionar o guard.

### Validation
- Launcher 1.9.10 iniciado pelo Windows PowerShell 5.1: renderização validada
  visualmente (acentos, ícones, botões e status corretos).
- `cargo test -p larp-gpu --lib`: 168 testes passaram antes das alterações de
  UI; o binário desta versão apenas reverte código já testado. Ainda sem ganho
  comprovado de FPS; a meta de 35 FPS permanece em investigação.
- Sessão real de 20/12 (1.9.10, 34 min): 448 amostras de desempenho; GPU limitada, com VRAM perto do orçamento e, no fim, queda para 8,9 e 4,4 FPS com dois alívios do VRAM guard. Não houve aviso explícito de underrun de áudio; o engasgo auditivo coincide com os engasgos de apresentação. O perfil pesado com XeSS 4x será retestado sem geração de quadros.

## [1.9.9] – 2026-12-19

Build experimental de desempenho. Os logs da 1.9.8 confirmaram que o jogo estava
limitado pela GPU, com parte do intervalo entre submissões esperando pela fila de
cópia. As mudanças abaixo são opcionais; ainda não há medição de FPS desta build.

### Changed
- Host GPU: quando o agrupamento de uploads está ativo, os uploads da fila de
  cópia (inclusive readbacks) são enviados logo após a coleta dos eventos do
  título, antes da preparação das listas de gráficos. A fila de cópia passa a
  trabalhar durante esse intervalo de CPU; a fila de gráficos continua esperando
  pelo mesmo fence, preservando a ordem. Desligável com
  `LARP_OPT_EARLY_COPY_UPLOAD=0`.
- Launcher: o perfil de teste deixa de forçar o trace pesado por padrão. O
  `aetos-perf` normal continua ativo; `AETOS_GPU_PASSES=1` e
  `AETOS_QUEUE_TRACE=1` continuam disponíveis para diagnóstico.
- FSR: a máquina seleciona FSR 3.1 em vez de 4 quando a opção está em automático.
  O valor explícito do usuário ainda tem prioridade.

### Validation
- `cargo test -p larp-gpu --lib`: 168 testes passaram (21 ignorados por
  exigirem GPU ou cache offline); build release concluído.
- Versão local e release preliminar; requer teste em jogo para confirmar ganho
  de desempenho e ausência de regressão visual.

### Tooling
- Launcher e release atualizados para 1.9.9.

## [1.9.8] – 2026-12-19

Correções de estabilidade a partir do log da sessão 1.9.7 (sem validação em GPU real
da nova build). O stutter e o crackling desta máquina não eram causados por um único
ponto: o pacer perdia o prazo em picos de entrega nativa, o guard de VRAM ficava
travado no primeiro corte e o buffer de áudio tinha só 60 ms de margem. Esta build
corrige os dois últimos; o pacer continua opcional e observável pelos contadores.

### Changed
- Áudio: o lead decodificado do XMA passa de 60 ms para 120 ms por padrão
  (`LARP_AUDIO_BUFFER_MS` continua aceitando 0–500 ms). Não altera o mixer nem a
  qualidade; dá mais folga ao worker de áudio durante picos de CPU/GPU.
- VRAM: o guard automático agora escala de 1 para 2 bandas de queda de textura se
  o uso continuar na faixa de alerta por 6 s depois do primeiro corte (que também
  força novo flush do cache de mips). A recuperação continua exigindo 15 s
  confortavelmente abaixo do target; um alívio real do primeiro corte evita a
  escalada. Continua desligável com `AETOS_VRAM_GUARD=0`.

### Tooling
- Launcher e release atualizados para 1.9.8.

## [1.9.7] – 2026-12-19

Portes experimentais de estabilidade e pacing do PengVIN para Windows, atrás de
opções desligadas por padrão. **Ainda sem validação em GPU real.**

### Added
- Pacing: `frame_latency_wait` (`LARP_FRAME_LATENCY_WAIT`) experimental usa
  `IDXGISwapChain2::GetFrameLatencyWaitableObject` para limitar a 1–3 quadros a
  fila na GPU, chamando o waitable apenas no evento de flip. O tempo gasto no
  waitable é descontado do orçamento do wait existente, sem somar um tick extra.
  É recusado quando há frame generation (XeSS, FSR proxy ou DLSS-G).
- Pacing: `frame_spin_us` (`LARP_FRAME_SPIN_US`, 0–2000 µs) aplica um tail de spin
  curto e opcional apenas ao wait bloqueante de flip. O bulk do wait usa timer
  Win32 de alta resolução, com fallback para o sleep antigo; `0` mantém o sleep
  original e não altera os waits de origin nem os polls.
- Compilação: `pipeline_heavy_cap` e `pipeline_heavy_bytes`
  (`LARP_PIPELINE_HEAVY_CAP`, `LARP_PIPELINE_HEAVY_BYTES`) limitam a
  concorrência dos pipelines pesados feitos por workers de background. “Pesado”
  é uma heurística pelo total de bytes de DXIL emitido (padrão 262.144), não uma
  previsão do tempo do driver; a admissão é desligada por padrão e não bloqueia
  threads do título nem pedidos urgentes.

### Tooling
- Launcher e versão de release atualizados para 1.9.7, com validação das novas
  opções em `options.ini` e documentação das variáveis de ambiente.

## [1.9.6] – 2026-12-19

Portes selecionados da Vodka 0.8 para a camada Aetos, atrás das opções experimentais
já existentes. **Ainda sem validação em GPU real.**

### Changed
- Shader: reescrita de ramificações AMD com condição `xor i1, true` para trocar os
  destinos sem inverter a condição; hlsl/f16 substituições e passagens experimentais
  adicionais permanecem sob `pr1029_*`.
- GPU: quarentena de slots pequenos do pager até a escrita de armazenamento publicada
  terminar, evitando reutilizar memória ainda em voo; cache normalizado de layouts de
  textura em shards limitados; flush de barreiras pendentes antes dos clamps indiretos;
  três passes de trilha/dispersão acima de 65.535 grupos entram no split indireto.

### Tooling
- Launcher e versão de release atualizados para 1.9.6.

## [2026.12.06-amd-4.3-test1] – 2026-12-06 (pre-release)

Test build for AMD Radeon RX 6000 (RDNA 2), on top of 2026.12.05-amd-4.2. Shader recompile: yes.

### Fixed
- RX 6000: the AMD crash fix (`heap_first_lane`) only in pixel shaders; in compute shaders the first
  thread's texture index went to every thread (crashes with damage effects and in cutscenes, #13;
  probably the green water and lights) (5d7f95f).
- RX 6000: compute 3e28ebd6128bd351 (first-cutscene crash) has its heap indices marked non-uniform,
  on by default on RX 6000; `LARP_HEAP_NONUNIFORM` / `heap_nonuniform` to change the list (39da78c).
- A second descriptor heap keeps its table until the GPU has run the list (22dd01b, from
  gamingwithhomie/larp a3eef66).
- Unfilled indirect draw and mesh records run empty; direct mesh dispatches are capped (e670613,
  from gamingwithhomie/larp 037e2b7).
- Boat mission: no hang after the binoculars scene (a128ae1, from gamingwithhomie/larp PR #103).
- Pipeline wait no longer drops one-time colour-table and skin draws (fea84bb, from
  gamingwithhomie/larp c048b3a, #335).
- The device-removed data is logged before a crash stops the game (464871e).

### Added
- First-person view: F7 or the F10 menu (1337ebc, from gamingwithhomie/larp PR #86).
- F10 menu: mouse and keyboard (Darner) on and off (464871e).
- Frame generation without the HUD in the generated frames (d2a20de, from gamingwithhomie/larp
  PR #84); off by default in the package (`fg_hudless`) after a crash report (#56).
- `LARP_DSP_GAIN` and `LARP_DSP_CONVOLVE=0` against crackling sound (e49298a).
- Package: launcher options Pipeline wait, CPU cores, Shader compile threads; `options.ini` keys
  `pipeline_wait`, `cpu_cores`, `compile_threads`, `heap_nonuniform`, `fg_hudless`, `leave_out`.

## [2026.12.05-amd-4.2] – 2026-12-05

Back to the base that worked: **2026.12.05-amd-3 with the RX 6000 fix of test build 3**. amd-4 and
amd-4.1 (upstream v1.1.0 merged) left characters drawn as their hair alone for some players and are
withdrawn; their changes come back one at a time once that is found. Built on gamingwithhomie/larp
v1.0.10.

### Fixed
- **AMD Radeon RX 6000 (RDNA 2) crash** ("device removed", exit -2005270523) a few seconds after
  entering the world: descriptor heap indices are read as one value for the wave before their handle
  is made (`heap_first_lane`, `LARP_HEAP_FIRST_LANE`). On by default on RX 6000 (AMD cards without
  byte offset views); `on` in `options.ini` (or the launcher) also on other AMD cards, which helped an
  RX 9000 that crashed at the gun shop. Found and measured on an RX 6750 XT by a tester.

### Added
- **Launcher** (`launcher.cmd`): a window to pick the console, frame rate, the AMD crash fix, mouse and
  keyboard, shader wave width, FSR frame generation version and GPU crash data, then start the game;
  it can also zip the logs for a bug report. Everything is kept in `options.ini`.
- `logs\system.log` at each start: graphics card and driver, CPU, RAM, Windows (no user names).
- `mesh_counts = exact` (`LARP_MESH_COUNTS`), a test switch ported from Darner; off, it did not fix
  the RX 6000 crash.

## [2026.12.05-amd-3] – 2026-12-05

Same `larp.exe` as 2026.12.05-amd-2; the package changes.

### Added
- **`gpu_debug = on`** in `options.ini` (`LARP_D3D12_DRED=1`): for each list of commands the runtime
  keeps how far the card came and the shader programs it ran, so a crash ("device removed",
  "device hung") names them in `logs\play.log` instead of "no breadcrumbs". Costs some speed;
  turn it on only to send a log of a crash. Off by default.

## [2026.12.05-amd-2] – 2026-12-05

Based on gamingwithhomie/larp up to **v1.0.10**.

### Added
- **Darner mouse and keyboard** as an option (`darner_mouse = on` in `options.ini`, or `LARP_MNK=1`):
  the mouse turns the camera 1:1 instead of emulating the right stick; mouse buttons follow the seat
  (on foot, driving, flying). Click into the window to capture the mouse, **F6** lets it go and takes it
  back, **[** and **]** change the sensitivity. Off by default; when on, the built-in mouse and keyboard
  is not used. Port by IndianStalker of Darner's code (GPL-3.0).
- **`bindings.ini`** beside `series-x.cmd` is read for the Darner keys without a switch
  (`LARP_MNK_BINDINGS` still wins). The package ships one with Darner's defaults.
- **Borderless fullscreen** in the F10 menu (on/off, takes effect at once, `LARP_BORDERLESS`).
  Alt+Enter still switches.
- **FSR frame generation version** can be pinned: `fsr_fg_version = 3.1 | 4.0` in `options.ini`
  (`LARP_FSR_FG_VERSION`). A pin the runtime refuses falls back to its own pick.
- **`LARP_FSR_VERSION=3`** pins the FSR upscaler to 3.1.6 (from gamingwithhomie's `amd-test`).
- `options.ini`: `wave_lanes`, `darner_mouse`, `fsr_fg_version`.
- The pipeline progress panel says that you can continue once the pipelines are compiled.

### Changed
- **English is the default language.** The OS language only when asked for (`LARP_LANGUAGE=auto`);
  any language can still be picked in F10.
- Merged gamingwithhomie/larp v1.0.7 to v1.0.10: water surface mosaic fix, letterbox/pillarbox on
  16:10, 21:9 and 32:9 monitors, faster pipeline prewarm, indexed DirectStorage checks, phone call
  audio, custom resolution fix, 7 UI languages, smoother built-in mouse look, stable shader cache keys
  across line endings.

### Fixed (AMD Radeon)
- **Faces and water:** compute programs that a card with 64-lane waves refused to translate (they were
  dropped, 14 dispatches per frame) are now tried without their early-outs and skips, and, if still
  refused, translated with the forms for 32-lane waves that are tested on NVIDIA. Every program that
  translated before stays as it was.
- Four replacement shaders made for 32-lane waves declare `WaveSize(32)`, so an AMD card runs them as
  NVIDIA does.
- **BVH builder atomic UAV fences** on AMD (`LARP_BVH_FENCES=0|1` overrides; from gamingwithhomie's
  `amd-test`, a port of VIctory-Belobug-AMD / Darner).

### Notes
- Use the **complete ZIP**: `bin\larp.exe` belongs to the `bin\shader-replace` of the same package.
- The first start translates every shader once (20 to 30 minutes).
- Known: with frame generation on as a Series X, the HUD wobbles (it goes through the interpolation);
  as a Series S it does not.
- Tested on an AMD Radeon RX 7800 XT (RDNA 3) with ray tracing on.

## [2026.12.05-amd-fix] – 2026-12-05

Based on gamingwithhomie/larp `1c2a608` with its changes up to `d5656ef3`.

### Fixed (AMD Radeon)
- **Black picture:** the descriptor heap is 1,000,000 views on every card, as on NVIDIA. On AMD it was
  2,097,152, while the replacement shaders have the slots of a 1,000,000-view heap built in (the null
  slots 606,782 and 999,999 and the heap view at 606,783): lighting and ray-traced shadows read other
  views and the picture came out black. `LARP_VIEW_HEAP=uncapped` keeps the larger heap.

### Added
- `LARP_HOST_MAX_WAVE` (32 or 64): the wave width the shader translator assumes; the card's widest by
  default.

### Notes
- The first start translates every shader once.
- Tested on an AMD Radeon RX 7800 XT (RDNA 3) with ray tracing on.
