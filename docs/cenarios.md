# Cenários de teste

Um cenário põe programas de pé em containers, roda passos em ordem e para no primeiro que
falhar. O que ele cria é só dele (`cenario-<nome>`): nada do que você tem aberto é usado nem
tocado.

Rodam pela tela **Testes** ou por `gerenciador-cli testar`. O nome do arquivo é o nome do
cenário, e só pode haver um com cada nome.

## De um ambiente

Em `ambientes/<ambiente>/cenarios/<nome>.toml`. Sobe os programas do ambiente, sem internet, com
os dados com que ele começa.

```toml
nome = "O pedido do site chega ao PPGS System"
ao_terminar = "remover"      # ou "manter", para olhar depois; numa falha, sempre mantém

[[passo]]
nome = "O site lê o cardápio"
requisitar = "GET /api/loja"         # feita pelo gerenciador, no lugar do site
de = "ppgs-site"
codigo = 200
guardar = { pizza = "/cardapio/pizzas/0/codigo" }     # da resposta, para os próximos passos

[[passo]]
nome = "O site envia um pedido incompleto"
requisitar = "POST /api/pedidos"
de = "ppgs-site"
cabecalhos = { Content-Type = "application/json", Origin = "http://localhost:5173" }
corpo = '{ "itens": [{ "codigo": "${pizza}" }] }'
no_contrato = false                  # opcional: este corpo é incompleto de propósito
codigo = 400
resposta_contem = '"erro": "contrato"'

[[passo]]
nome = "O receptor cai"
provocar_falha = "fora-do-ar"        # ou "nenhuma", para voltar ao normal

[[passo]]
nome = "O PPGS System continua de pé"
executar = ["test", "-s", "/dados/pedidos_web/publicado/loja.json"]
em = "ppgs-system"
limite_s = 45                        # sem isto, 30
```

O primeiro passo só começa quando cada ligação com `pronto` responde 200 nesse caminho. Depois de
`iniciar` ou `reiniciar` um programa no meio do cenário, quem espera por ele é um passo, como em
[pc-desligado.toml](../ambientes/pedidos-do-site/cenarios/pc-desligado.toml).

## De um projeto

Em `projetos/<projeto>/cenarios/<nome>.toml`. Sobe instâncias iguais, chamadas `maquina-a`,
`maquina-b` e assim por diante.

```toml
nome = "Três máquinas se descobrem"
instancias = 3               # sem isto, 1
rede = "isolada"             # ou "internet"

[[passo]]
nome = "Todas entram na malha"
esperar_log = "Peer encontrado"
em = "todas"                 # ou uma instância: "maquina-a"
limite_s = 60

[[passo]]
nome = "A lista de peers está completa"
executar = ["python", "docker/listar_peers_teste.py"]
em = "maquina-a"
saida_contem = "maquina-b"   # opcional; sem isto, basta terminar com código 0

[[passo]]
nome = "Uma máquina cai e as outras seguem"
parar = "maquina-c"          # também: iniciar, reiniciar
```

Uma instância nova do PPGS System nasce sem a chave da malha. Os cenários que sincronizam
pedidos precisam de um passo que pareie as máquinas antes.

## Os passos

Cada um tem um `nome`, exatamente uma ação e, se quiser, `limite_s`.

| Ação | O que faz | Campos |
| --- | --- | --- |
| `iniciar`, `parar`, `reiniciar` | Muda um programa | |
| `esperar_log` | Espera um texto no log, desde o começo do cenário | `em` |
| `executar` | Roda um comando, separado em argumentos, dentro de um programa | `em`, `saida_contem` |
| `provocar_falha` | Passa a provocar uma falha, ou nenhuma | |
| `requisitar` | Faz uma requisição no lugar de um programa | `de`, `para`, `cabecalhos`, `corpo` e os da resposta |
| `esperar_requisicao` | Espera um programa fazer uma requisição. Cada uma serve a um passo só | `de` e os da resposta |

Os da resposta:

- `codigo`: o código que ela deve ter.
- `sem_resposta = true`: quem perguntou deve ficar sem ela.
- `resposta_contem`: um trecho dela.
- `no_contrato = false`: não confere o contrato da rota. Sem isto, sempre confere.
- `guardar`: nomes para partes dela, por [JSON Pointer](https://www.rfc-editor.org/rfc/rfc6901).

`${nome}` usa o que foi guardado no caminho, no corpo, nos comandos e nos textos esperados.
`${amanha}` já vem guardado: é o dia seguinte, como `2026-12-31`. Nos cabeçalhos, `${segredo}` é a
senha entre os programas.

## Quando um falha

O relatório diz o passo, o motivo e as últimas requisições. Os containers ficam parados, com os
dados: veja o log com `gerenciador-cli logs cenario-<nome>/<programa>` e apague com
`gerenciador-cli remover cenario-<nome> --sim`. Rodar o cenário de novo também os apaga.
