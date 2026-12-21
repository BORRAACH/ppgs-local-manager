# 8. Um ambiente isolado é um sandbox com projetos diferentes

**Situação:** aceita, dezembro de 2026.

**Contexto.** Um sandbox tinha um projeto só, com várias instâncias. Um ambiente precisa de um
container para cada projeto, na mesma rede e sem internet. O site precisa abrir no navegador, e
uma rede sem internet não publica portas.

**Decisão.**

- *O projeto passa do `Sandbox` para a `Instancia`.* O do sandbox vira opcional: existe quando
  todas as instâncias são do mesmo projeto, e é o das que se adicionarem. Sem ele, o sandbox é de
  um ambiente, tem o nome dele, e quem diz o que roda é a descrição. Os rótulos do Docker são os
  mesmos: o que já existia continua sendo lido.
- *A escuta fica na máquina*, atendendo só no endereço da ponte daquela rede. Os containers a
  alcançam e não alcançam a internet. Para eles, `${escuta:…}` vira esse endereço.
- *O navegador usa `localhost`.* A escuta leva a porta do projeto até o container, byte a byte. O
  carrinho do site usa `crypto.randomUUID`, que o navegador só oferece em `localhost` ou HTTPS.
- *Os containers são refeitos a cada início*, para valer o que mudou no projeto, na imagem ou na
  descrição. Os dados ficam, e só "Remover" os apaga.
- *Isolado é o padrão*, como nos sandboxes. Rodar direto na máquina continua existindo, porque é
  como se vê a janela do PPGS System.

**Alternativas.** O `docker compose` faria a rede e os containers, mas traria outro formato e
outra fonte da verdade. Pôr a escuta em um container exigiria uma imagem do gerenciador e
deixaria a gravação com outro dono. Publicar portas (`-p`) exigiria uma rede com internet.

**Consequências.** O estado dos containers é perguntado ao Docker a cada dois segundos enquanto o
ambiente roda. Em container, o programa precisa atender na mesma porta que em `local.porta`.
