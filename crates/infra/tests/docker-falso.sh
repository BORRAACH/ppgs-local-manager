#!/bin/sh
# Faz o papel do `docker` nos testes. $1 é a pasta do teste: cada chamada é anotada
# em chamadas.txt, e respostas/<subcomando> (se existir) é a saída.
pasta=$1
shift
echo "$*" >>"$pasta/chamadas.txt"
case "$1" in
network | image) nome="$1-$2" ;;
*) nome="$1" ;;
esac
if [ -f "$pasta/erros/$nome" ]; then
    cat "$pasta/erros/$nome" >&2
    exit 1
fi
[ -f "$pasta/respostas/$nome" ] && cat "$pasta/respostas/$nome"
# Os contínuos ficam abertos até serem mortos.
case "$1" in
logs | events) exec sleep 60 ;;
exec) [ "$3" = demorar ] && exec sleep 60 ;;
esac
exit 0
