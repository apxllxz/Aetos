# Áudio do Aetos: pós-processamento restaurado sem estalos (1.9.25)

Registro da investigação de 25/12/2026 que sucedeu ao corte de áudio da
1.9.24 e originou a release 1.9.25. Na 1.9.24 o padrão virou `audio_reverb=off`, o que executa o
**dry bypass** do DSP. Isso resolveu estática e cortes, mas trocou dois
problemas por outros dois:

- telefones, rádios e alto-falantes perderam o efeito de pós-processamento
  (voz "seca", sem a coloração do IR do título);
- os retornos de convolução (cujos streams são somente wet) passaram a
  receber o sinal seco com ganho automático, somando uma cópia do áudio
  seco ao mix — passos e sons diretos soavam duplicados.

## Causa raiz

O motor de convolução particionada herdado da base victory-bodgy calculava:

- FFT do bloco atual zero-preenchido na **primeira** metade, lendo a
  **segunda** metade da inversa;
- nenhum bloco anterior na entrada (sem overlap-save);
- Nyquist descartado (o slot imaginário do bin 0 do espectro empacotado é
  um valor real; o algoritmo antigo o tratava como parte do DC).

Com isso a resposta por bloco não é a convolução causal do IR. O resultado
tem descontinuidades nas fronteiras de bloco (estalos/pipocos), muito mais
audíveis quando o IR é curto e forte (telefone/rádio, 19 partições) do que
nas caudas longas de ambiente. O "IR simulado" que existia antes apenas
colocava os taps na segunda metade do FFT para tentar acomodar o motor
antigo; essa aproximação não equivale à convolução causal (medido em Python:
RMS 0.061 contra 0.035 da referência direta, correlação 0.91). Aumentar
ganho ou baixar um limitador não corrigia a forma de onda.

A referência upstream `#5132` resolve os dois primeiros pontos com
overlap-save e tratamento explícito de DC/Nyquist. O código não foi
copiado diretamente porque a base do `aetos` usa FFT complexa própria;
o equivalente foi implementado em `modules/dsp.rs`.

## Correção

`crates/larp-hle/src/modules/dsp.rs`:

1. **Overlap-save completo em `ConvolutionState::process`**: a entrada do
   FFT é `[bloco_anterior, bloco_atual]`; a saída válida é a segunda metade
   da inversa; cada partição continua pareada com o bloco `t-k` do anel.
   O estado anterior é mantido por `previous`.
2. **Espectro empacotado correto**: DC é real, Nyquist é real no slot
   imaginário do bin 0, bins 1..1023 são complexos. O produto escalar trata
   DC e Nyquist separadamente (`ir_nyquist`, `ring_nyquist`).
3. **Resposta simulada (`LARP_DSP_SIM`, ligada por padrão quando a
   convolução está desligada)**: reconstrói os IRs do título com o layout
   empacotado correto, encurta caudas longas a 512 ms, normaliza pela
   energia e pelo nível do IR original, posiciona os taps na **primeira**
   metade e reempacota o Nyquist. O ganho curto do telefone fica em
   ~3.0–3.75× sobre o alvo normalizado; há um soft ceiling em ±0.95.
4. `LARP_DSP_CONVOLVE=1` usa a convolução completa agora também com
   overlap-save correto (reverb cru continua opt-in e não foi o caminho
   validado para uso diário).
5. Fallbacks: `LARP_DSP_SIM=0` restaura o dry bypass antigo (sem efeito nos
   telefones e com possível duplicação); `LARP_DSP_DUMP_IR=<dir>` despeja
   os primeiros 12 IRs simulados; `LARP_AUDIO_STATS=<ms>` é a telemetria
   opt-in. Todos desligados por padrão.

## Validação

- `cargo test -p larp-hle --lib`: **128 passaram, 0 falharam, 6 ignorados**.
  Os testes de DSP agora incluem uma referência FIR causal direta contra
  a saída overlap-save de 3 partições e 5 blocos (inclui retorno do anel),
  atraso por partição, sanitização de NaN/Inf e escala do ganho.
- Execução real com o build `larp-overlap-sim-20261225-2222.exe`
  (`play-overlap-sim.log`, 25/12/2026 22:25–22:27): os IRs de 19 partições
  do telefone/rádio foram carregados com `orig_level` 7.2–8.9 e
  `simulated_rms_gain` 3.04–3.75. A telemetria mostrou `under_events=0`,
  `dsp_bad=0`, `dsp_conv=1217` por 2 s, `dsp_avg_us=66`, `dsp_max_us=213`.
- Confirmação do usuário após testar uma chamada de telefone:
  **"AGORA FICOU BOM O AUDIO"**.
- O jogo foi fechado pelo usuário normalmente; não houve crash.

## Como usar / reverter

- Padrão atual: `options.ini` sem `audio_reverb` (ou `audio_reverb=off`) →
  `LARP_DSP_CONVOLVE=0` → `LARP_DSP_SIM` ligado → efeitos simulados.
- Sem efeitos, como na 1.9.24: `LARP_DSP_SIM=0`.
- Convolução completa (experimental): `audio_reverb=on` ou
  `LARP_DSP_CONVOLVE=1`.
- Binário bom da release 1.9.25: `bin\larp.exe` (SHA-256
  `833f0d43de1c486ed17a5645e6faa18607cb0bf22ae4d9b88ef7200d50419d07`,
  14 523 392 bytes); cópia de validação em
  `C:\Aetos\bin\larp-overlap-sim-20261225-2222.exe`.
  Rollback da 1.9.24 oficial:
  `C:\Aetos\bin\larp-official-1.9.24-backup-20261225.exe`.

