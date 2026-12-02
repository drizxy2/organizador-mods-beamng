# Resumo do projeto

Consulte este resumo antes de abrir muitos arquivos do projeto. Ao concluir mudanças relevantes, atualize-o para refletir o estado real. Não inclua chaves, senhas, tokens ou outros segredos.

## Verificação do código-fonte

- Para responder perguntas sobre comportamento ou implementação, confira primeiro o código-fonte relevante; use este resumo e o `README.md` como contexto e confirmação, não como substitutos da implementação.
- Se a resposta vier apenas da documentação ou do resumo, deixe essa limitação explícita.

## Objetivo

Organizador local de mods `.zip` do BeamNG.drive: cataloga, classifica e permite ativar/desativar arquivos entre a pasta ativa `mods`, o armazenamento externo `mods-desativados` e subpastas legadas que exigem revisão.

## Estrutura

- `README.md`: requisitos, uso, comportamento, compilação e limitações.
- `organizar-mods-beamng.ps1`: implementação PowerShell 5.1+, com menu de terminal e GUI WinForms; não depende de módulos externos.
- `rust/beamng-mods/Cargo.toml`: manifesto e dependências da aplicação Rust.
- `rust/beamng-mods/src/lib.rs`: lógica compartilhada de caminhos, inspeção/classificação de ZIPs, estados, conflitos e movimentação; contém testes unitários.
- `rust/beamng-mods/src/main.rs`: aplicação GUI e argumentos da versão Rust; varre os arquivos em uma thread separada.
- Não há pastas `tests/` ou `reports/` separadas; os testes Rust ficam em `src/lib.rs`.

## Comandos Rust

Execute na raiz do projeto:

```powershell
cargo build --release --manifest-path .\rust\beamng-mods\Cargo.toml
cargo fmt --manifest-path .\rust\beamng-mods\Cargo.toml -- --check
cargo clippy --manifest-path .\rust\beamng-mods\Cargo.toml -- -D warnings
cargo test --manifest-path .\rust\beamng-mods\Cargo.toml
```

## Decisões de design e pendências

- O PowerShell é a implementação de referência; a versão Rust oferece uma GUI nativa, sem menu de terminal.
- A classificação é heurística, baseada em caminhos e metadados do ZIP. Itens em subpastas gerenciadas ficam em estado “revisar”; itens inválidos ou não reconhecidos não podem ser movidos.
- ZIPs são inspecionados sem extração ou execução. Toda movimentação mostra origem, destino e conflitos; exige confirmação `SIM` e nunca sobrescreve destinos existentes. `-WhatIf`/`--what-if` simula sem alterar arquivos.
- O destino de desativados deve ficar fora da pasta ativa. A pasta ativa é informada pelo usuário ou descoberta em `%LOCALAPPDATA%\BeamNG.drive`.
- Não há backlog/roadmap explícito no repositório. Antes de usar, confirme que o caminho informado é realmente a pasta ativa do jogo.

## Limitações e validação atual

- Nesta máquina, `cargo` e `rustc` não estão instalados/no `PATH`; build, formatação, Clippy e testes Rust não foram executados.
- Não há suíte E2E documentada. A validação automatizada disponível são os testes unitários em `src/lib.rs`.
- O programa não verifica qual pasta de mods a instalação do BeamNG realmente carrega; a categorização pode ser imprecisa.
- Só são percorridas a raiz, a pasta de desativados e subpastas de categorias conhecidas; não há rollback automático para um lote parcialmente concluído.
- A GUI PowerShell requer Windows/WinForms e sessão STA. Miniaturas Rust suportam PNG/JPEG; a GUI PowerShell aceita outros formatos de imagem.

## Regra permanente de conclusão

Ao terminar qualquer tarefa neste projeto:
a) Atualize o STATUS.md: o que foi feito, resultado dos testes (fmt, clippy, testes, build quando se aplicar) e o que ficou pendente ou bloqueado.
b) Estados permitidos para o Copilot: Pendente, Em andamento, Implementado (aguardando teste). O estado Concluído só pode ser marcado pelo usuário, depois que ele testar. Nunca marque Concluído por conta própria, nem um marco que dependa de teste meu ou de validação com o programa real.
c) Nunca desmarque marcos de planejamento/decisão já marcados [x].
d) Rode primeiro: & 'D:\APPS\git\scripts\sync-notion.ps1' -DryRun
   Se as únicas mudanças forem as da tarefa atual, rode sem -DryRun. Se houver qualquer outra alteração, pare e me mostre.
e) Confirme no Notion e termine a resposta com UMA linha:
   'Notion: sincronizado (X/Y)' ou 'Notion: FALHOU - motivo'.
f) Nunca faça push sem eu pedir. Se o sync falhar, não esconda: diga na última linha e siga.
