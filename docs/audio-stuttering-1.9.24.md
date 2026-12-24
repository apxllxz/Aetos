# Áudio em baixo FPS: cortes, estática e o que resolveu (1.9.24)

Registro da investigação feita em 24/12/2026 sobre o áudio "picotado" e com
estática no `aetos`, para referência futura. Complementa o
[`CHANGELOG.md`](../CHANGELOG.md) e [`environment-variables.md`](environment-variables.md).

## Resumo executivo

Havia **dois problemas diferentes** somados:

1. **Estática** – o caminho de convolução/reverb do DSP (`chad.dll`, `dsp.rs`)
   estava ativo por padrão. Desligá-lo pelo caminho antigo (`LARP_DSP_CONVOLVE=0`)
   zerava a saída das convoluções: telefone, TV e vozes do mundo ficavam mudos.
   A correção foi trocar esse caminho por um **dry bypass real** (entrada seca +
   rampa de ganho, como na Victory Bogdy) e passar o launcher a usar
   `audio_reverb = off` por padrão. Com o reverb ligado a estática continuava
   mesmo depois de sanitizar entradas não finitas; o reverb permanece como
   opt-in experimental, não como padrão.
2. **Cortes de ~10 ms** – em cenas pesadas (≈20–27 FPS), o PCM gravado na saída
   do host tinha rajadas exatas de 480 frames estéreo (10 ms em 48 kHz) de
   zeros digitais: até 9,5% das amostras numa captura a 20,6 FPS. Esses cortes
   **não eram underrun do anel XMA**: o diagnóstico mostrou `under_events = 0`
   e o anel quase sempre cheio (23/23 blocos). Nas linhas ativas o anel não
   esvaziava; os
   zeros apareciam depois dele, no mixer do título/XAudio2/WASAPI. O problema
   diminuía para praticamente nada em cenas mais leves: a 26,8 FPS a captura
   final teve apenas 1 rajada de 10 ms em 20 s (0,05% dos samples), contra 154
   rajadas de 480 frames em 20 s a 20,6 FPS. O mecanismo exato dentro do mixer
   do título não é observável pelo código do `aetos`; a correção validada foi
   **libopus 1.5.2 (como a Victory Bogdy) + dry bypass + reverb off**, que
   eliminou a estática e, no cenário testado, os cortes.

O decoder Opus anterior (`opus-pure`) também divergia da referência (a Victory
usa libopus 1.5.2). O porte do libopus foi feito com o código-fonte oficial
1.5.2 em `third-party/opus-1.5.2` e o wrapper `crates/aetos-opus`; o caminho
`opus-pure` continua disponível por `LARP_OPUS=pure` para A/B.

Os ~25 FPS têm relação **indireta**: o áudio não precisa acompanhar o frame e
o anel/decoder não estavam em underrun. O que se observou foi mais cortes em
cenas de frametime alto; o áudio foi mantido desacoplado e não se alterou o
pipeline gráfico. Não houve ganho de FPS atribuível à correção de áudio.

## Pipeline observado

```
guest XMA (APU)
  → audio.rs: decoder Opus/XMA → PCM lead buffer → anel de blocos XMA
  → mixer de áudio do título
  → XAudio2 (xaudio2_9.dll, passthrough do host)
  → WASAPI → placa de som

DSP paralelo (chad.dll): dsp.rs computa convolução mono 1024 samples / FFT 2048
  → TVs, telefones e alto-falantes do mundo
```

- `crates/larp-hle/src/modules/audio.rs`: ring lock, agendador, MMCSS
  `Pro Audio` + prioridade `HIGHEST` para o mixer do título, `lead_ms = 120`
  (`LARP_AUDIO_BUFFER_MS`) e hold de 150 ms (`LARP_XMA_HOLD_MS`, já ajustado na
  1.9.23). O decode roda fora da thread de render.
- `crates/larp-hle/src/modules/dsp.rs`: convolução em CPU (particionada,
  FFT 2048) usada pelo caminho do `chad.dll`.
- `crates/larp-hle/src/modules/apu.rs` + `crates/aetos-opus`: decodificação Opus.
- `xaudio2_9.dll`: resolvido pelo passthrough do host; não há backend de áudio
  alternativo ativo em paralelo.
- `tools/dist/bin/launch.ps1`: opções `audio_reverb`/`audio_gain` e variáveis
  `LARP_DSP_*`.

## Evidências medidas

Capturas de loopback WASAPI (48 kHz, estéreo) analisadas por FFT/energia e
contagem de runs de zero digital por amostra (>= 8 samples) nos mesmos scripts
locais de diagnóstico. "Runs de 480" = 480 frames estéreo = 10 ms exatos.

| Captura (20–25 s, gameplay) | Configuração | Runs de zero (>=400 amostras) | Runs de 480 | % samples zero | RMS (dBFS) |
|---|---|---:|---:|---:|---:|
| baseline | `opus-pure` + reverb on | 55 | 54 | 2,92% | -35,4 |
| dspoff | `opus-pure` + convolução zerada | 232 | 231 | 9,55% | -24,8 |
| dry run 1 | libopus + dry bypass + reverb off | 163 | 154 | 9,51% | -23,3 |
| dry run 2 | libopus + dry bypass + reverb off | **1** | **1** | **0,05%** | -26,5 |
| reverb | libopus + reverb on | 45 | 42 | 2,89% | -26,9 |
| menu | libopus + dry bypass (alto FPS) | **0** | 0 | 0,00% | -39,6 |

Outras observações que separam as hipóteses:

- **Não era artefato de captura:** um tom limpo de 15 s não teve nenhum run
  >= 400 amostras; sob estresse de CPU também não (runs normais de até 9
  samples). Em menu, com FPS alto, não houve nenhum run de zero.
- **Não era underrun do anel XMA:** no log de `play-libopus-dry2.log`, as linhas
  ativas de áudio tiveram `under_events = 0`, `avail_min` 19–23,
  `dsp_bad = 0`, `dsp_avg` ≈ 2 µs e `pass_max` < 1,7 ms. O maior run de zeros
  lido do anel ficou abaixo de 960 amostras i16 (= 480 frames estéreo), curto
  demais para explicar os 480 frames zerados na saída. O anel não estava vazio;
  os zeros surgem depois dele.
- **A estática não era (somente) NaN/Inf:** o `dsp.rs` passou a sanitizar
  entradas não finitas (porte da Victory, upstream #5132); `dsp_bad` ficou 0,
  mas o teste com reverb ligado e libopus continuou com estática audível. A
  correção prática foi o dry bypass + reverb off. A sanitização permanece como
  proteção barata.
- **libopus não foi sozinho a cura dos cortes:** a dry run 1, já com libopus,
  ainda teve 154 runs de 480 frames a 20,6 FPS. A dry run 2, a 26,8 FPS, teve
  apenas 1. Os cortes restantes dependem da carga/cena (frametimes), não do
  decoder Opus isoladamente. O libopus melhorou a decodificação de voz/telefone
  (a referência Victory usa o mesmo libopus 1.5.2).
- **Mudanças de FPS (csv de frame-times):** run 1: 40,77 fps médio na sessão
  inteira (inclui menu), 20,61 fps e p99 79 ms na janela de gameplay; run 2:
  52,25 fps na sessão, 26,78 fps e p99 62 ms na janela. Reverb on: 38,86 fps na
  sessão, p95 51 ms. São cenas/capturas diferentes; não é um benchmark
  controlado de ganho de FPS. O código gráfico não foi alterado.

## O que mudou

- **`crates/aetos-opus/` (novo):** wrapper seguro de libopus 1.5.2
  (`opus_decoder_create`, `opus_decode_float`, reset, checagem de erros e
  drop) + `build.rs` compilando o fonte oficial em `third-party/opus-1.5.2`
  (2,8 MB, licença BSD em `COPYING`). Sem dependências externas em runtime.
- **`crates/larp-hle/src/modules/apu.rs`:** `Decoder` agora usa libopus por
  padrão; `LARP_OPUS=pure` restaura o `opus-pure` (fallback automático se o
  libopus não inicializar). O log passa a mostrar `decoder="libopus"`.
- **`crates/larp-hle/src/modules/dsp.rs`:**
  - `LARP_DSP_CONVOLVE=0` agora **passa sinal seco** (`dry_passthrough`, com
    rampa de ganho e `bypass_gain` automático limitado a +12 dB), em vez de
    zerar a saída. `LARP_DSP_BYPASS_GAIN=auto|off|<dB>` ajusta o ganho.
  - `LARP_DSP_SANITIZE` (padrão ligado): zera apenas entradas não finitas antes
    da FFT; `0` restaura o caminho antigo para A/B.
  - `LARP_DSP_GAIN` continua limitando o volume das convoluções reais (0–4).
- **`crates/larp-hle/src/modules/audio.rs`:** telemetria **opt-in** de pipeline
  (`LARP_AUDIO_STATS=<ms>`, desligada por padrão): underruns, disponibilidade do
  anel, gaps entre callbacks, tempo de decode/pass, runs de zero lidos e taxas
  de refill, reportados por thread própria — nunca log síncrono no hot path.
  Sem a variável, os hooks são apenas leituras de `OnceLock`.
- **`tools/dist/bin/launch.ps1`:** `audio_reverb` passa a `off` por padrão;
  `on` continua aceito para reproduzir o reverb (e limpa `LARP_DSP_CONVOLVE`
  herdado do ambiente). `audio_reverb=off` define `LARP_DSP_CONVOLVE=0`.
- **`docs/environment-variables.md`:** variáveis novas/alteradas documentadas.

## Validação antes × depois

| Cenário | Antes | Depois (dry run 2, gameplay) |
|---|---|---|
| Estática/ruído de reverb | presente no baseline e no reverb on com libopus | ausente no teste do usuário; dry run 2 sem runs de 10 ms |
| Voz/telefone | `opus-pure` + convolução; voz sumia/estática | libopus + dry bypass; usuário relatou áudio limpo |
| Runs de 10 ms em 20 s | 163 (dry run 1 a 20,6 FPS), 232 (dspoff) | **1** (a 26,8 FPS) |
| Underrun do anel XMA | 0 eventos; anel ≈ cheio | 0 eventos; `avail_min` 19–23 |
| Buffer (lead/hold) | 120 ms / 150 ms | mantidos (sem aumento de latência) |
| FPS médio/1% low | sessão 40,8 fps; gameplay 20,6 fps/p99 79 ms | sessão 52,3 fps; gameplay 26,8 fps/p99 62 ms (cena diferente; não atribuído à correção) |
| Veredito do usuário | "injugável", cortes + estática | "resolveu 100% ou o bug ficou tão sutil que não consegui perceber" |

**Limitação honesta:** a dry run 1, ainda a 20,6 FPS médios, continuou com
cortes de 10 ms. A dry run 2, a 26,8 FPS, praticamente não os teve. Portanto,
os cortes restantes em cenas extremamente pesadas (stalls de shader/I/O,
< ~20 FPS) não podem ser declarados eliminados para toda e qualquer carga;
o que foi validado é a eliminação da estática e a melhora drástica no cenário
testado. O ponto exato no mixer do título/XAudio2 onde os 10 ms são zerados
fica fora do código aberto deste repositório.

## Como testar / reverter (A/B)

Em `options.ini` (o launcher ainda não expõe controle de reverb):

```ini
; padrão recomendado na 1.9.24: sem convolução, sinal seco audível
audio_reverb = off

; reproduz a estática antiga (reverb real por convolução)
audio_reverb = on
```

Variáveis úteis (ver [`environment-variables.md`](environment-variables.md)):

| Variável | Efeito |
|---|---|
| `LARP_OPUS=pure` | volta ao decoder `opus-pure` (A/B) |
| `LARP_DSP_CONVOLVE=0` | dry bypass (equivalente a `audio_reverb=off`) |
| `LARP_DSP_SANITIZE=0` | desliga a sanitização de não finitos (A/B; padrão on) |
| `LARP_DSP_BYPASS_GAIN=auto\|off\|<dB>` | ganho do dry bypass; `auto` segue o nível da resposta |
| `LARP_AUDIO_STATS=500` | uma linha de telemetria a cada 500 ms no `play.log` |
| `LARP_XMA_HOLD_MS` / `LARP_AUDIO_BUFFER_MS` | hold do decoder / lead do PCM (padrões 150/120 ms) |

Reverter a correção: `git revert <commit-da-1.9.24>` (ou voltar à tag
`aetos-1.9.22`) e reconstruir. Para apenas comparar comportamento, as flags
acima evitam rebuild.

## Próximos passos (fora desta correção)

- Se voltarem cortes em cenas < ~20 FPS, capturar `LARP_AUDIO_STATS=500` +
  loopback e correlacionar os timestamps dos runs de 480 frames com os picos
  de frametime; investigar o mixer/XAudio2 do título (ex.: prioridade das
  threads internas do XAudio2 ou afinidade) — não há evidência ainda para
  alterar isso.
- Reverb/`chad.dll` real: só reativar como padrão depois de isolar a estática
  (testar IRs, ganhos e sanitização com capturas A/B). Hoje o dry bypass é
  intencionalmente sem reverb; a latência não foi aumentada.
