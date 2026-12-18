# Só as dependências do PPGS System: o código entra montado em /app quando a
# instância sobe, então mudar o código não refaz a imagem.
#
# O contexto do build é a raiz do PPGS-System.
FROM python:3.14-slim

# O que o Qt6 precisa mesmo sem tela (lista do docker/Dockerfile do PPGS-System).
RUN apt-get update && apt-get install -y --no-install-recommends \
        libgl1 libegl1 libxkbcommon0 libfontconfig1 libfreetype6 libdbus-1-3 \
        libxcb-cursor0 libxcb-icccm4 libxcb-image0 libxcb-keysyms1 libxcb-randr0 \
        libxcb-render-util0 libxcb-shape0 libxcb-xinerama0 libxcb1 libx11-6 \
        libglib2.0-0 libgssapi-krb5-2 \
    && rm -rf /var/lib/apt/lists/*

# As versões exatas do uv.lock, num ambiente fora de /app.
ENV UV_PROJECT_ENVIRONMENT=/opt/venv UV_PYTHON_DOWNLOADS=never UV_LINK_MODE=copy
RUN pip install --no-cache-dir uv
WORKDIR /dependencias
COPY pyproject.toml uv.lock ./
RUN uv sync --frozen --no-install-project --no-cache

ENV PATH=/opt/venv/bin:$PATH
WORKDIR /app
