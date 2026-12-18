# 1. egui oficial, com o visual portado do PdfCraft

**Situação:** aceita, dezembro de 2026.

**Contexto.** O PdfCraft usa uma versão própria do egui (craft-libs). Queremos o mesmo
visual e as mesmas regras.

**Decisão.** Usar o egui publicado no crates.io e portar só os tokens, as transições
e as ideias de interação.

**Consequências.** As atualizações e a documentação são as oficiais, e o projeto não
depende do ritmo de outro. Em troca, melhorias visuais do PdfCraft precisam ser
trazidas à mão, e detalhes de renderização podem diferir.
