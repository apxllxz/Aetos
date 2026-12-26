# Sistema 3 — Native PC (Tequila) no Aetos 1.9.26

> **Status: beta / experimental.** O motor padrão continua sendo o **Classic (Aetos)**
> (`bin\larp.exe`). O Sistema 3 só é usado quando `engine = native` é escolhido no
> launcher (ou no `options.ini`). Testado neste ambiente apenas em **AMD Radeon
> RX 6800 XT 16 GB (RDNA 2), driver 32.0.21045.35002**, com GTA VI build
> `game_scarlett_master.exe` 1.0.2.1 (dump `GTA6.Xbox.v1.0.2.1-CYBERLEEK`).

## O que é

O **Sistema 3** é o renderizador nativo de PC do
[recompdev/tequila](https://github.com/recompdev/tequila) (`v0.7.1`,
commit base `2dc2158901de419991d1d2c8ff8d1de4b51bab73`), empacotado dentro do
Aetos e selecionável no launcher. Em vez de traduzir os comandos `D3D12_XS` para
D3D12 (caminho clássico do Aetos), ele executa o programa de PC que a própria
Tequila gera a partir do executável do jogo e fala D3D12 diretamente com a
placa.

O Aetos **não embute** os arquivos-fonte da Tequila no formato de patch do
jogo; o que entra no pacote é o runtime construído a partir do commit fixado,
mais um patch pequeno para permitir o fallback de memória compartilhada em
placas AMD (ver abaixo).

## Arquivos instalados

```
Aetos\
  bin\
    tequila.exe               host raiz da Tequila (recompilado com o patch AMD)
    D3D12\D3D12Core.dll       runtime D3D12 Agility SDK 1.620.2 (o mesmo já usado pelo Aetos)
    native\
      tequila_native.dll      renderizador nativo (recompilado com o patch AMD)
      tequila-native.exe      auxiliar "maker" (gera native\tequila.exe / listas de pipelines)
      D3D12\D3D12Core.dll     cópia do Agility SDK usada pelo renderizador nativo
      tequila.exe             GERADO no primeiro uso (~120 MB) — não é distribuído
      render.pack             GERADO no primeiro uso (~1,26 GB) — não é distribuído
      render.pipelines        GERADO no primeiro uso (~62 MB) — não é distribuído
  licenses\tequila\           licenças e atribuições da Tequila e de terceiros
  cache\pipelines\pc\         cache de pipelines compilados (gerado, pode crescer dezenas de GB)
  logs\tequila.log            log do host raiz
  logs\native.log             saída de console do host nativo
  logs\tequila-native.log     log do renderizador nativo (também em logs\)
```

`render.pack`, `render.pipelines`, `.from` e `missing.txt` são **arquivos
gerados por máquina/placa** e não devem ser copiados entre instalações nem
incluídos em releases. O `package-release.ps1` só leva os binários e licenças.

## Como selecionar

1. Abra o `launcher.cmd`.
2. Na aba **Home**, em **Profile & recommendations**, escolha **Render engine**:
   - `Classic (Aetos)` — padrão, usa `bin\larp.exe` (nada muda para quem não
     quer testar);
   - `Native PC - System 3 (beta)` — usa `bin\tequila.exe` + `bin\native\`.
3. Clique em **Save**. A escolha fica em `options.ini` na chave
   `engine = native` (ou `engine = classic`). O `launch.ps1` antigo ignora a
   chave; o atual valida que o valor é `classic` ou `native`.
4. Clique em **Start Game**.

O `launch.ps1` faz o seguinte antes de iniciar o renderizador nativo:

- confere `bin\tequila.exe`, `bin\D3D12\D3D12Core.dll`,
  `bin\native\tequila_native.dll`, `bin\native\tequila-native.exe` e
  `bin\native\D3D12\D3D12Core.dll`;
- executa `tequila.exe native-card`; se a placa não passar no teste, registra
  no log `native: cannot start on this PC (...) ; using the Aetos classic
  renderer for this launch.` e **cai automaticamente para o Classic**;
- limpando as variáveis `LARP_*`/`AETOS_*` da sessão, define
  `LARP_ENGINE=native`, aponta `LARP_GAME_DIR` para a pasta do jogo escolhida
  no launcher, `LARP_DATA_DIR=<Aetos>\data`, `LARP_CACHE_DIR=<Aetos>\cache`,
  `LARP_FSR_PATH/DLSS_PATH/XESS_PATH` para `bin\fsr|dlss|xess` e
  `LARP_LOG_FILE=<Aetos>\logs\tequila.log`;
- executa `tequila.exe run "<título>" --execute [--console series-s]
  [--stream-budget N] -- [-skipToIIS]` com diretório de trabalho `bin\`,
  redirecionando a saída para `logs\native.log`.

Se a falha ocorrer **depois** do `native-card` (por exemplo, um erro dentro do
renderizador nativo), o `launch.ps1` apenas repassa o código de saída do host
nativo; o fallback automático do script cobre somente a checagem de arquivos e
o `native-card`. Para voltar ao Classic, selecione `Classic (Aetos)` no
launcher (ou `engine = classic` no `options.ini`).

Detalhes de como o `launch.ps1` foi alterado estão no diff
`tools/dist/bin/launch.ps1` (bloco `Native PC (System 3)`); a seleção na UI
está em `tools/launcher.ps1` (`CmbEngine`, `$engines`, `Save-Choices`).

## Primeiro uso: preparação (uma vez por máquina/placa)

Na primeira execução nativa, a Tequila **não abre o jogo imediatamente**. Ela
prepara os arquivos derivados do jogo em duas etapas, mostrando uma janela
"Tequila" com progresso:

1. **Shaders** — lê os shaders do jogo e gera `native\render.pack`
   (~1,26 GB) e, em seguida, `native\tequila.exe` (~120 MB). Nesta máquina
   (RX 6800 XT) essa etapa levou cerca de 14 minutos.
2. **Pipelines** — compila os pipelines D3D12 que o jogo usa (dezenas de
   milhões de entradas na primeira vez; o progresso aparece como
   `PROGRESS N/13122183 Building pipelines (step 2 of 2), XX %`). É a etapa
   longa (dezenas de minutos; depende da CPU). O resultado é gravado em
   `cache\pipelines\pc\` e é reaproveitado nas próximas execuções.

Enquanto a janela "Tequila" de preparação estiver aberta, **não feche** nem
mate o processo. Todos os passos são retomáveis: o que já foi gravado no cache
não é refeito.

### Espaço em disco e cache

- Deixe pelo menos ~7,5 GB livres na unidade do Aetos para os arquivos gerados
  (`render.pack` ~1,3 GB + `render.pipelines` + cache).
- O cache de pipelines pode crescer com o tempo (até centenas de GB, conforme
  a Tequila for guardando variantes de cena/pipeline); a própria Tequila para
  de crescer quando o espaço livre cai abaixo de ~40 GB.
- Para liberar espaço, feche o Aetos e apague `bin\native\render.*` (serão
  refeitos na próxima execução nativa) ou `cache\pipelines\pc` (as pipelines
  serão recompiladas). O caminho Classic não usa esses arquivos.

## Correção AMD / RDNA 2 (patch da Tequila)

O runtime oficial `v0.7.1` aceita NVIDIA e placas cujo Windows oferece memória
de vídeo escrita pela CPU no lugar (*in-place*). **Nesta máquina** (RX 6800 XT,
driver 32.0.21045.35002, Windows 11 24H2+), a consulta
`D3D12_OPTIONS16.GPUUploadHeapSupported` retorna `true` com o Agility SDK
1.620.2, então o próprio `tequila.exe native-card` oficial **já passa** desde
que `D3D12\D3D12Core.dll` esteja ao lado do executável. Sem essa DLL o teste
falha antes, com `no card: ... makes no Direct3D 12 device ...` (é o runtime
ausente, não falta de recurso da placa).

O que o oficial não fazia era ativar sozinho o fallback de memória comum
(*shared memory*) em AMD quando o Windows/driver não oferece memória
*in-place*: era preciso definir `LARP_PC_RENDER_SHARED=1`. O patch torna esse
fallback o padrão **em AMD (PCI vendor `0x1002`) somente quando** a memória
*in-place* não está disponível (por exemplo, Resizable BAR desligado, outro
Windows, ou o teste forçado com `LARP_PC_RENDER_GPU_UPLOAD=0`). Em NVIDIA nada
muda:

- `native/crates/tequila-pc/src/render/cvv.rs`
  - `shared_setting()` lê `LARP_PC_RENDER_SHARED` (`1`/`on` = liga;
    `0`/`off` = desliga; `None` quando não definido);
  - `shared_on()` usa o valor explícito quando existe; quando não há variável,
    devolve `true` apenas para AMD, usando o vendor guardado em `VENDOR` pela
    consulta `there()`; `by_windows`, `by_driver`, `has` e `heap` passam a
    usar `shared_on()`;
  - a mensagem de aviso e a dica (`advice`) agora citam AMD e o fallback
    automático;
  - em NVIDIA o comportamento original permanece (NVIDIA só usa o fallback
    com `LARP_PC_RENDER_SHARED=1`).
- `apps/larp/src/native/card.rs`
  - `Can::of(device, in_place)`; em `find()`, para AMD, considera
    `in_place = asks || shared`, onde `shared` é `true` por padrão em AMD
    (desligável com `LARP_PC_RENDER_SHARED=0`); `asks` continua sendo
    `vendor == NVIDIA && LARP_CVV=1`;
  - o restante do teste (suporte a bindless, tiles, mesh shaders, raytracing
    tier) continua igual. **Não é um bypass** do hardware: a placa ainda tem
    que passar nos testes de recursos; o patch só deixa de exigir memória
    in-place quando o fallback compartilhado está disponível. O `native-card`
    do host raiz consulta os recursos diretamente; quem usa `shared_on()` é o
    renderizador (`tequila_native.dll`).

Variáveis úteis (para executar `tequila.exe` diretamente ou depurar; o
`launch.ps1` limpa `LARP_*` antes de iniciar o host nativo, então elas não são
repassadas pelo botão Start Game atualmente):

| Variável | Efeito |
|---|---|
| `LARP_PC_RENDER_SHARED=0` | desliga o fallback compartilhado (volta a exigir o in-place do Windows/driver) |
| `LARP_PC_RENDER_SHARED=1` (ou `on`) | força o fallback compartilhado (também em NVIDIA, como antes) |
| `LARP_PC_RENDER_GPU_UPLOAD=0` (ou `off`) | dentro do renderizador (`cvv.rs::by_windows`), finge que o Windows não oferece heap in-place, para testar o fallback; **não afeta** o `native-card`, que consulta `D3D12_OPTIONS16` direto |
| `LARP_PC_RENDER_GPU_UPLOAD=1` | não tem efeito especial: o código só trata `0`/`off`; qualquer outro valor mantém a consulta normal ao Windows |

O fallback usa memória comum no lugar da VRAM escrita pela CPU. Por isso
pode ficar **mais lento** do que uma placa com Resizable BAR / in-place; o
patch não promete desempenho, apenas faz o renderizador nativo iniciar em AMD
RDNA 2. Para desempenho, habilite Resizable BAR na BIOS quando a placa
suportar.

O patch é somente aquele em [`docs/patches/tequila-amd-rdna2.patch`](patches/tequila-amd-rdna2.patch)
(`git -C C:\tequila diff`, 2 arquivos, +43/−15 linhas). O restante da
Tequila foi mantido idêntico ao upstream.

## Recompilar do zero (resumo)

1. Clonar `https://github.com/recompdev/tequila` no commit
   `2dc2158901de419991d1d2c8ff8d1de4b51bab73` (tag `v0.7.1`) em
   `C:\tequila` e aplicar `docs/patches/tequila-amd-rdna2.patch`.
2. Compilar o workspace nativo (rodando o Cargo de dentro de
   `C:\tequila\native`), com `DXC`, Rust `x86_64-pc-windows-msvc` e as
   variáveis do `scripts\build-release.ps1` (`CARGO_PROFILE_RELEASE_LTO=fat`,
   `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`, `CARGO_ENCODED_RUSTFLAGS` com
   `-C target-cpu=x86-64-v3` e remaps):
   - `cargo build --release --locked -p tequila-game --lib --target x86_64-pc-windows-msvc`
     → `tequila_native.dll` (no build original a saída ficou em
     `C:\tequila\target-native\native\x86_64-pc-windows-msvc\release`; no
     rebuild com o patch, com `CARGO_TARGET_DIR=C:\tequila\target-native`,
     em `C:\tequila\target-native\x86_64-pc-windows-msvc\release`);
   - `cargo build --release --locked -p tequila-game --bin tequila-native --target x86_64-pc-windows-msvc`
     → `tequila-native.exe` (mesma pasta).
3. Compilar o host raiz (`C:\tequila`, sem `TEQUILA_NATIVE_*` para não embutir
   os binários; usa o `native\` ao lado do executável):
   - `cargo build --release --locked -p larp --features native-pack --target x86_64-pc-windows-msvc`
     → `C:\tequila\...\release\tequila.exe`. Nesta máquina usamos
     `CARGO_TARGET_DIR=D:\tequila-root-target` (saída em
     `D:\tequila-root-target\x86_64-pc-windows-msvc\release\tequila.exe`).
4. Copiar para o Aetos:
   - `tequila.exe` → `Aetos\bin\tequila.exe`;
   - `tequila_native.dll`, `tequila-native.exe` →
     `Aetos\bin\native\`;
   - `D3D12\D3D12Core.dll` (Agility SDK 1.620.2, o mesmo do Aetos/release da
     Tequila) → `Aetos\bin\D3D12\D3D12Core.dll`;
   - `licenses\*` e `ATTRIBUTION.md` da release → `Aetos\licenses\tequila\`.
   Não copie `render.pack`/`render.pipelines`/cache gerados na build; eles
   são produzidos na primeira execução.
5. Opcional: `tequila.exe translate` / `prepare-shaders` / `native-card`
   continuam disponíveis para diagnóstico (ver `tequila.exe --help`).

Os logs/comandos completos desta build estão em
`C:\tequila\build-logs\BUILD_NOTES.md` e `C:\tequila\build-logs\release-*.log`.

## Diagnóstico e solução de problemas

- **`native: cannot start on this PC (...)` no console do `launch.ps1`**:
  leia a mensagem; se for `native-card:` com recusa de memória, verifique
  Resizable BAR/`LARP_PC_RENDER_SHARED` (ou se a placa realmente suporta os
  recursos exigidos). Sem `native-card` OK, o Aetos inicia o Classic.
- **`logs\tequila-native.log` / `logs\native.log`**: erros de inicialização do
  renderizador nativo (shader/pipeline/device). `logs\tequila.log` é o log do
  host raiz (versão/build id).
- **Ficou preso em "Building pipelines"**: é a preparação inicial; ela pode
  levar dezenas de minutos. Não inicie duas instâncias ao mesmo tempo (a
  segunda espera/falha no cache). O Classic pode ser usado enquanto isso.
- **Retornar ao Classic**: launcher → Home → Render engine → `Classic (Aetos)`
  → Save → Start Game.
- **Desinstalar o Sistema 3**: apague `bin\tequila.exe`, `bin\native\` e
  `licenses\tequila\` (e, se quiser, `cache\pipelines\pc`); o Classic segue
  funcionando.

## Créditos e licenças

- [recompdev/tequila](https://github.com/recompdev/tequila) — renderizador
  Native PC (v0.7.1, commit `2dc21589`), usado sob a licença do projeto;
  atribuições de terceiros em `licenses\tequila\ATTRIBUTION.md` e
  `licenses\tequila\*LICENSE*.txt`.
- O patch AMD/RDNA 2 deste repositório é licenciado junto com o Aetos
  (GPL-3.0), nos termos permitidos pela licença da Tequila; consulte os
  arquivos de licença citados.

## Validação

Medida nesta máquina em 26/12/2026: **AMD Radeon RX 6800 XT 16 GB, RDNA 2,
driver 32.0.21045.35002**, jogo `GTA6.Xbox.v1.0.2.1-CYBERLEEK\game`
(`game_scarlett_master.exe`). Nada foi testado em NVIDIA ou em outra AMD.

### `native-card` e builds

- `tequila.exe native-card` oficial (release v0.7.1) **já aceita** esta placa
  quando `D3D12\D3D12Core.dll` está ao lado do executável: exit 0, com
  `card: AMD Radeon RX 6800 XT, driver 32.0.21045.35002, programs for amd-64+half+rdna2`.
  Sem a DLL: falha de criação de device D3D12. Com
  `LARP_PC_RENDER_GPU_UPLOAD=0`, e também com `LARP_PC_RENDER_SHARED=0`, o
  teste oficial continua aceitando (in-place real disponível aqui). O mesmo
  vale para os binários com o patch.
- Build nativo sem patch: `tequila_native.dll` em 6m57s, `tequila-native.exe`
  em 20s. Rebuild com o patch (2 fontes): **5m37s** no total;
  `tequila_native.dll` 19.696.640 B, `tequila-native.exe` 275.456 B.
- Host raiz com o patch: `cargo build --release --locked -p larp --features
  native-pack` levou **19m14s**; `tequila.exe` 55.604.224 B
  (`sha256 f107011794bc2b2bd21bca13ca7b5b91d5669c553fe70eeee7b6f758dce8ffc8`),
  `TEQUILA_BUILD_ID=2dc2158-20261226214007`. Só avisos de `dead_code` do
  `larp-pack` e `linker_messages`.

### Primeira preparação (Tequila stock v0.7.1, sem patch)

Execução limpa em `D:\tequila-test\app` (`run --execute --console series-x
-- -skipToIIS`), iniciada 18:49:26:

- etapa 1 (fazer `native\render.pack`): **13m43s** → `render.pack`
  1.259.981.772 B, `native\tequila.exe` 120.201.728 B;
- etapa 2 (pipelines): **~46,7 min** para 114.388 de 114.398 (10 não
  compilam em AMD, o primeiro é o `glass prepass`); a etapa termina com
  código 3 ("not every pipeline was made before play"), mas o jogo abre
  normalmente; cache `cache\pipelines\pc` fica com ~110 MB em
  `pipelines.bin` + `pipelines.list`.
- O jogo abriu em 2560x1440 (janela `Americas`): log do renderizador com
  `1500 frames in 30 s` e `0 panics`. Na tela de seleção de conta apareceu
  "Compiling shaders" sob demanda (milhares de pipelines restantes,
  incluindo os do menu); a execução stock foi encerrada após essa evidência.

### Fluxo Aetos 1.9.26 (launcher → host raiz → nativo)

- Launcher real: `Render engine` → `Native PC - System 3 (beta)` → **Save**
  gravou `engine = native` em `options.ini`; **Start Game** chamou
  `launch.ps1`, que executou `bin\tequila.exe run` com `LARP_ENGINE=native`.
  `logs\native.log`: `engine native`, placa aceita, host nativo
  `C:\Aetos\bin\native\tequila.exe`.
- Reaproveitamento: `render.pack` stock foi adotado (só a nota do maker em
  `native\render.pack.from` foi atualizada para o maker novo) e
  `native\prepared.txt` foi gerado; o host raiz **não** recompilou o pack.
  O programa nativo, porém, ainda recompilou o conjunto "finished" do
  **place** dele (o caminho `C:\Aetos\bin\native`): **115.226 de 115.226 em
  42,9 min** (10 não compilam; 42.9 min foi o preparo, a janela do jogo abriu
  em seguida).
- Jogo pelo host nativo do Aetos: janela `Americas`; tela `SELETOR DE CONTA`
  (`PLAYER A`) desenhada em 2560x1440. Ao abrir, apareceu "Compiling shaders"
  sob demanda (4.165 pipelines restantes; 68 em 0,8/s no início, 2.902 de
  4.165 = 49% a 32/s em ~5 min) e, concluído esse trecho, o aviso sumiu. Logs
  ao final: `24000 frames, 406 s; 1 contexts, 0 panics`;
  `60.0 fps, 16.7 ms/frame, 11 draws/frame`. Nos primeiros 96 s foram
  5.400 quadros (~56/s, incluindo o carregamento); `screen: 5398 frames shown`
  e memória da placa 2.894 MB de 15.569 MB. Captura só da janela (PrintWindow,
  sem o desktop) em
  `C:\Aetos\logs\_diag_shots\aetos_native_game_window.png`.
- O jogo ficou aberto nessa tela de seleção de conta; **gameplay além do
  seletor de conta não foi percorrido nesta validação** (a Tequila stock
  ficou na mesma tela). O log de 24.000 quadros sem `panics` e a tela de
  seleção desenhada são a evidência de renderização nativa coletada aqui.
- logs: `C:\Aetos\logs\native.log`, `C:\Aetos\logs\tequila-native.log`,
  `C:\Aetos\logs\tequila.log`; cache nativo em `C:\Aetos\cache\pipelines\pc`
  (≈110 MB, 8 arquivos, incluindo `finished-ec7bc08d8db83426.bin` 1,84 MB e
  `ready-0d79b3984bd71615.bin`). Os 61 minutos da preparação stock e os
  42,9 minutos da recompilação nativa do Aetos foram medidos separadamente:
  numa instalação nova, sem pack/cache aproveitados, espere **as duas coisas**
  (mais a compilação sob demanda na tela de conta).
