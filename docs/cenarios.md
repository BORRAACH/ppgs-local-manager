# Cenários de teste (planejado)

> Nada disto executa ainda. Este documento fixa o formato para a próxima etapa.

Um cenário sobe um sandbox, roda passos em ordem e para no primeiro que falhar. Um
comando simples é um cenário de um passo.

Os arquivos ficam ao lado do projeto: `projetos/<projeto>/cenarios/<nome>.toml`.

```toml
nome = "Três máquinas se descobrem"
instancias = 3
rede = "isolada"             # ou "internet"
ao_terminar = "remover"      # ou "manter", para investigar; numa falha, sempre mantém

[[passo]]
nome = "Todas entram na malha"
esperar_log = "Peer encontrado"
em = "todas"                 # ou uma instância: "maquina-a"
limite_s = 60

[[passo]]
nome = "A lista de peers está completa"
executar = ["python", "docker/listar_peers_teste.py"]
em = "maquina-a"
limite_s = 30
saida_contem = "maquina-b"   # opcional; sem isto, basta terminar com código 0

[[passo]]
nome = "Uma máquina cai e as outras seguem"
parar = "maquina-c"          # também: iniciar, reiniciar
```

Cada passo tem exatamente uma ação: `executar`, `esperar_log`, `iniciar`, `parar` ou
`reiniciar`.

## O que falta para executar

1. Uma operação nova na porta `MotorDeSandbox`: rodar um comando dentro de uma
   instância (`docker exec`), com saída e código.
2. O tipo `Cenario` e o estado de uma execução em `dominio`.
3. Um `Efeito` que roda os passos e devolve um `Evento` por passo.
4. A tela Testes e o subcomando `testar`, com saída JUnit ou JSON para automação.

Uma instância nova do PPGS System nasce sem a chave da malha. Os cenários que
sincronizam pedidos precisam de um passo que pareie as máquinas antes.
