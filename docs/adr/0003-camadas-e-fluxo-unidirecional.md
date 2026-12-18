# 3. Camadas e fluxo unidirecional

**Situação:** aceita, dezembro de 2026.

**Contexto.** O mesmo comportamento precisa servir à GUI, à CLI e, no futuro, a
cenários de teste e agentes. O egui redesenha a cada quadro e não pode esperar E/S.

**Decisão.** Quatro camadas com dependências em um só sentido, verificadas por
`cargo xtask camadas`. O estado vive na `Sessao`, que não faz E/S e troca `Efeito`s
e `Evento`s com um executor em threads.

**Consequências.** As regras são testadas sem janela e sem Docker. Um recurso novo
passa por mais arquivos do que em um programa de camada única; a tabela "Onde mexer"
de [arquitetura.md](../arquitetura.md) mostra quais.
