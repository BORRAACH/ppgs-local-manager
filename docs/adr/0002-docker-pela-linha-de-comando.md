# 2. Docker, pela linha de comando

**Situação:** aceita, dezembro de 2026.

**Contexto.** O PPGS System já tem cenários em Docker. Precisamos de rede isolada com
multicast entre instâncias, limites de recursos e imagens reproduzíveis.

**Decisão.** Os sandboxes são containers Docker, controlados pelo comando `docker` com
saída em JSON, atrás da porta `MotorDeSandbox`.

**Alternativas.** A API por biblioteca (bollard) traz o tokio e muitas dependências
por poucas chamadas. O bubblewrap não exige instalação, mas teríamos de construir
rede, imagens e limites nós mesmos.

**Consequências.** Tudo o que fazemos pode ser repetido e depurado no terminal. É
preciso instalar o Docker, e o grupo `docker` equivale a root. Cada chamada custa um
processo, o que é irrelevante neste volume.
