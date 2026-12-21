# 7. Uma escuta entre os programas, e nunca o servidor de verdade

**Situação:** aceita, dezembro de 2026. O servidor simulado saiu na
[decisão 10](0010-o-receptor-de-verdade-nos-ambientes.md).

**Contexto.** O PPGS Site não fala com o PPGS System: o navegador envia o pedido a um
servidor, e o PPGS System pergunta a ele, a cada 15 segundos, o que há na fila. Para ver
essa conversa e testá-la, alguém precisa estar no meio. O cliente HTTP do PPGS System ignora
o proxy do sistema, então um proxy comum não o veria.

**Decisão.** Um *proxy reverso* por ligação. A descrição do ambiente dá uma porta a cada
ligação, e cada programa recebe, por variável de ambiente, o endereço da sua em vez do
servidor.

- *Um processo próprio*, que é este mesmo executável com outro argumento. O PID fica anotado
  como o de qualquer projeto: fechar o gerenciador não corta a conversa, e a CLI e a GUI veem
  o mesmo.
- *Só destinos desta máquina.* Um endereço é recusado já na leitura: nenhum teste alcança o
  servidor de verdade, nem por engano de digitação. Por isso também não há HTTPS.
- *Um servidor simulado* responde por padrão. Ele cumpre o que os dois lados esperam (registrar,
  listar, confirmar, não repetir a mesma tentativa) e provoca falhas a pedido.
- *O que passa vai para um arquivo*, uma troca por linha, que só o usuário lê: há nomes,
  telefones e endereços. As senhas são trocadas por "(escondido)" antes de gravar. O arquivo
  tem limite de tamanho, e cada corpo também.
- *Dados próprios.* Cada programa grava em uma pasta do ambiente, e o segredo entre eles é
  sorteado para cada ambiente.

**Alternativas.** O `mitmproxy` faria mais, mas é outro programa para instalar e não sabe o que
é um pedido. Capturar pacotes exigiria root. Mudar os dois projetos para registrarem o que fazem
misturaria o teste com o que se testa.

**Consequências.** São threads e `httparse`, sem tokio: um ambiente tem poucas conexões. Só
HTTP/1.1, uma requisição por conexão. O simulado é a nossa leitura do contrato: quando o servidor
de verdade puder rodar aqui, basta pôr a porta dele em `destino`.
