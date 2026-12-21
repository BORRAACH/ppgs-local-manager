# Só as dependências do site: o código entra montado em /app quando a instância sobe,
# então mudar o código não refaz a imagem.
#
# O contexto do build é a raiz do PPGS-Site.
FROM node:24-slim

WORKDIR /dependencias
COPY package.json package-lock.json ./
# Em /node_modules, e não em /app: o Node procura nas pastas acima da do código, e /app
# é montado somente leitura.
RUN npm ci --no-audit --no-fund && mv node_modules /node_modules

ENV PATH=/node_modules/.bin:$PATH
WORKDIR /app
