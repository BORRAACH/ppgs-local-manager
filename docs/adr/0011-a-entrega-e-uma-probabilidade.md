# 11. Quem diz se entregamos é a loja, e na dúvida é o atendente

**Situação:** aceita, dezembro de 2026.

**Contexto.** A taxa é do bairro, e quem a define é o atendente, ao fazer uma entrega. Até onde a
pizzaria entrega não é uma distância: depende de quanto tempo o motoboy ficaria fora, e há bairros
recusados mais perto do que outros aceitos. O site comparava nomes de bairro sozinho, errava as
abreviações, misturava cidades e exigia um CEP que a loja não usa.

**Decisão.**

- *O site pergunta, o receptor responde.* `POST /api/entrega` recebe o endereço e devolve `entrega`
  com a taxa, `confirmar` ou `nao_entrega`. O pedido é avaliado de novo ao chegar.
- *O endereço vai no corpo*, e não na URL, que acabaria em registros pelo caminho. O receptor não o
  guarda.
- *O receptor não calcula.* O PPGS System publica a situação pronta de cada bairro em
  `entrega.json`. A tabela inteira, as probabilidades e os motivos não saem da loja.
- *Sem taxa conhecida, o pedido entra "a confirmar".* O total fica sem a taxa, e o atendente a combina
  no WhatsApp antes de imprimir.
- *A chance de entregar é uma probabilidade*, que aprende com as entregas, as recusas e os bairros em
  que nunca se entrega (`services/probabilidadeEntrega.py`, no PPGS System). Ela só decide sozinha
  para recusar um bairro sem taxa, abaixo de 15%.
- *Com a loja fechada ou fora do ar, o site não envia pedidos.*

**Alternativas.** Um raio até o bairro recusado mais próximo recusaria bairros atendidos do outro lado
da cidade. Publicar a tabela de taxas funcionaria com o PC desligado, mas a loja não quer pedidos
nessa hora. Um serviço de mapas na internet receberia o endereço dos clientes.

**Consequências.** A estimativa é tão boa quanto o que se registra: as recusas por telefone não são
anotadas, e só as dos pedidos do site ensinam. O cenário `entrega` cobre as três respostas, com nomes
de bairro; o modelo e o mapa da cidade são testados no PPGS System.
