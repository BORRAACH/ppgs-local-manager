# Atribuição

## PdfCraft

As regras de interface, os tokens de cor, as medidas e as transições vêm do
[PdfCraft](https://github.com/storytold/pdfcraft), licença MIT, commit
`78522f062a3e6c95d3d5b4b59c012a309343acbf`. O aviso de direitos autorais está em
[recursos/licencas/MIT-pdfcraft.txt](recursos/licencas/MIT-pdfcraft.txt).

O código portado está em `crates/ui/src/tema.rs` (a partir de
`crates/ui-egui/src/theme.rs`). O resto da interface foi escrito aqui, seguindo as
mesmas ideias.

Três cores foram ajustadas para o texto ter contraste de 4,5:1 nos dois temas, e as
de estado (sucesso, alerta, erro) são nossas.

## Arquivos de terceiros

As licenças estão em `recursos/licencas/`. `cargo xtask recursos` confere esta
tabela; ao incluir ou trocar um arquivo, atualize a linha dele.

| Arquivo | Origem | Licença | SHA-256 |
|---|---|---|---|
| `recursos/fontes/Inter-Medium.ttf` | Inter, via PdfCraft | OFL 1.1 | `97ad806f526e41546d46365bb3a393145f75b7b1568913db74549ad8b8dba872` |
| `recursos/fontes/Inter-Regular.ttf` | Inter, via PdfCraft | OFL 1.1 | `40d692fce188e4471e2b3cba937be967878f631ad3ebbbdcd587687c7ebe0c82` |
| `recursos/fontes/Inter-SemiBold.ttf` | Inter, via PdfCraft | OFL 1.1 | `78a843fade9d4612a5567302fb595b56976eb5fcebf4fea5a5912d638bafcde3` |
| `recursos/fontes/JetBrainsMono-Regular.ttf` | JetBrains Mono, via PdfCraft | OFL 1.1 | `e6fd0d7e91550b3ed2b735d4312474362c4716edc4fc0577a0f61ed782d5aed1` |
| `recursos/icones/archive.svg` | Lucide 1.94.0 | ISC | `78c732e34e232db63af06a2330b4448045cfdf49b48b59f2d31922df54c7bb17` |
| `recursos/icones/arrow-down-to-line.svg` | Lucide 1.94.0 | ISC | `d44032ba6c8d27fa6b1589831a4cf5e22acf3b1e7bb7852913c1bf323b1fd7de` |
| `recursos/icones/arrow-right-to-line.svg` | Lucide 1.94.0 | ISC | `afcf1bab89107f5c96bd4deb2261e108b2638693b9fcb90bd9ecde2676077ede` |
| `recursos/icones/boxes.svg` | Lucide 1.94.0 | ISC | `89bfb37efe6fb50b35f3c5da15c5727873b8626a4dfb76584ad382bd550c0b19` |
| `recursos/icones/check.svg` | Lucide 1.94.0 | ISC | `7f33acc9a77a61659531044525fc008edebe215bf4dcf1c789c8674ad3277db0` |
| `recursos/icones/chevron-down.svg` | Lucide 1.94.0 | ISC | `66ea878e72ed3488bb3b464c39dfdccee8d1f78e560dccea40e5e12da0e87e87` |
| `recursos/icones/chevron-up.svg` | Lucide 1.94.0 | ISC | `d09f13fcbef3c493ead7e4663b5ee91804fec38d5edb5e7cc3acfbd547641cf4` |
| `recursos/icones/circle-check.svg` | Lucide 1.94.0 | ISC | `9711e045a5999f8a3b0782eb88e09b04e0559bc7b379dcc0a4ae645223e10345` |
| `recursos/icones/circle-stop.svg` | Lucide 1.94.0 | ISC | `f16e7a8627b8f16a300336948547701c6bdc1ea58a97a8e6b4ec6ba269683d89` |
| `recursos/icones/circle-x.svg` | Lucide 1.94.0 | ISC | `bcd8788901e6f29e1b231a81ba5e707d083d06cb4848a28f29407fab4f8e0b64` |
| `recursos/icones/cloud-download.svg` | Lucide 1.94.0 | ISC | `450f110a14000b4430337513bf5e6bf7767806b8846355e1a4e12a19ea96fa36` |
| `recursos/icones/copy-plus.svg` | Lucide 1.94.0 | ISC | `c00df1c952c3c8ec74468845cecca365ac659e6de6d7410a786f45017eb24458` |
| `recursos/icones/copy.svg` | Lucide 1.94.0 | ISC | `ea80e566c7a12628a447cb53179b19aea4f60b9143e2becd0d0f20bf260e5718` |
| `recursos/icones/download.svg` | Lucide 1.94.0 | ISC | `3daeee13ded5a3afa2198b1bb4e2262d163922f97d96ac6ff9953e8ed4fe039d` |
| `recursos/icones/eraser.svg` | Lucide 1.94.0 | ISC | `838d4355dd49340523c38a22a2d23f1aca72ef42f8eba79f6a0c84bf6e27b929` |
| `recursos/icones/file-plus.svg` | Lucide 1.94.0 | ISC | `bbcf862a2a4425baa8a5bda39c7f16ec1d283816a3db77baf84f2e8766dd223e` |
| `recursos/icones/file-text.svg` | Lucide 1.94.0 | ISC | `52ca55846c202335fb870c8aa23e9345630ec10489303756d62e750f7109605c` |
| `recursos/icones/flask-conical.svg` | Lucide 1.94.0 | ISC | `a2ce857c159bef4c128a6d9f0b6dcbd6504ecf1a2a670ee220efd14fd032b561` |
| `recursos/icones/folder-open.svg` | Lucide 1.94.0 | ISC | `ee57452b40e71df310214091dd9da1941a397c83197b8ff8d7ae66dd4242578b` |
| `recursos/icones/folder-search.svg` | Lucide 1.94.0 | ISC | `ddcdf0c312320d13a9e327793e73c3a056309e91da1ca630fe1531db81aed247` |
| `recursos/icones/folder.svg` | Lucide 1.94.0 | ISC | `f0d92b94b797a8ab7d4c4ae33c3236c47f64068351b4e14bdb5014ee42898a39` |
| `recursos/icones/git-branch-plus.svg` | Lucide 1.94.0 | ISC | `22f7efce48be69dbdc2dd6aa1c9d46e5201d1bf4a25d2b63e708f7e00efa5c0d` |
| `recursos/icones/git-branch.svg` | Lucide 1.94.0 | ISC | `041f04acc8f92657b849540f0440e2e85d0df0b8da2365611e81b9bebfafc4eb` |
| `recursos/icones/git-commit-horizontal.svg` | Lucide 1.94.0 | ISC | `ca299006eb3a4f6f0d1852212370a8125ba8194429e15c5b571c7f4edabcd49c` |
| `recursos/icones/git-merge.svg` | Lucide 1.94.0 | ISC | `1199a8738328e9faa9d1e18b4053e6849a473aa9456117006c92681f6d547477` |
| `recursos/icones/globe.svg` | Lucide 1.94.0 | ISC | `82c6b8fa0b8e8d775ec9becd86f74a4e50bff7bee4c81f7362de45348504f14d` |
| `recursos/icones/house.svg` | Lucide 1.94.0 | ISC | `28216c479005731ef5e382e7d8627eda2b129b019eb1f3d9de9f5915576d448e` |
| `recursos/icones/info.svg` | Lucide 1.94.0 | ISC | `bc977a64eb96f3e9c1041ffd09a3fceb70e3e65c02b571f76064062ed31f3cb9` |
| `recursos/icones/list-checks.svg` | Lucide 1.94.0 | ISC | `08d26ab05aaf724222c4c0cd5a19d5eae753b2a5fff0eb2d81759dde11bac6b6` |
| `recursos/icones/list-minus.svg` | Lucide 1.94.0 | ISC | `7b0aa87e259495e54a1619d3ecb75b5e4873e13fc5ca760811762702e85b4606` |
| `recursos/icones/list-plus.svg` | Lucide 1.94.0 | ISC | `416b579ca6f60752c31769fced8b30d6271940775dacf980ab85ec8c15268b0c` |
| `recursos/icones/loader-circle.svg` | Lucide 1.94.0 | ISC | `043021bb903919668804bdb6fee0342072e4ffea5f03fbd857774c440179ad3b` |
| `recursos/icones/log-out.svg` | Lucide 1.94.0 | ISC | `f24b5b45c05a3acc346af8095408f6ba197ff58ea1641a4f2cb25a9702d2c0ac` |
| `recursos/icones/minus.svg` | Lucide 1.94.0 | ISC | `a0c743ab6dbf545d8a6e19ef3874f48ede686ce68d25e231bd81f540d97b1f19` |
| `recursos/icones/monitor.svg` | Lucide 1.94.0 | ISC | `d1a443233345724859de8e4fb48968ba91e885e12ddbd710701548bd91b39428` |
| `recursos/icones/moon.svg` | Lucide 1.94.0 | ISC | `205b959e940d5841f0ce1d09c933153da9d9c94130a54d5cc0c68c2af1d403da` |
| `recursos/icones/package.svg` | Lucide 1.94.0 | ISC | `69d6bc7650d26c4d24dd55eb22791607b982ce7637073944c256f1f61575509d` |
| `recursos/icones/panel-left.svg` | Lucide 1.94.0 | ISC | `029f67b9e3eeb7ddf7c7c499b174c50388725e8ea50d4ea59ed7dbaf8d61cb82` |
| `recursos/icones/pencil.svg` | Lucide 1.94.0 | ISC | `7e1ca7a6f5c1eb949671df762f2baadd32f5bd841d43153c3a15279af7d78d0c` |
| `recursos/icones/play.svg` | Lucide 1.94.0 | ISC | `d7c34786135922a92b6896f6c2384ceeb0346afbf6041dc79982011411409833` |
| `recursos/icones/plus.svg` | Lucide 1.94.0 | ISC | `7f6af73bf1ff6c4bca3f18351c8d1bdec6749c0c2530c4de5da85d520c21df17` |
| `recursos/icones/refresh-cw.svg` | Lucide 1.94.0 | ISC | `2e10dd403c85a24f163d59fc6151aa21147fe9402e1305dfc8979208caee8944` |
| `recursos/icones/rotate-cw.svg` | Lucide 1.94.0 | ISC | `ddcfe6d87240475946935e77411cd4d15a06f3d28a9b921bafed224ebe953668` |
| `recursos/icones/save.svg` | Lucide 1.94.0 | ISC | `ee9d56a7fec4b20dd6689546d41f68219ea8cbd67f99bd17a1bdaff5be6edb53` |
| `recursos/icones/scroll-text.svg` | Lucide 1.94.0 | ISC | `57739b59816cedf5b2fd92559784431ce59f3d14eb77eabb659591b6789e223d` |
| `recursos/icones/search.svg` | Lucide 1.94.0 | ISC | `283d371c2e433817bb9c0c8310caa6c77fa4177c0f4f1168d9c83b97af7389dc` |
| `recursos/icones/server.svg` | Lucide 1.94.0 | ISC | `f7bea54b609dc488f3b848995014041846b2443fd2a880653e9e583d7a034f61` |
| `recursos/icones/square.svg` | Lucide 1.94.0 | ISC | `bd979354f0ab184b95cecf03eedefe40c2dc65830ac6d7e60017b2b25a354acb` |
| `recursos/icones/sun.svg` | Lucide 1.94.0 | ISC | `a3955c8b0425fcc5c9ba12d2bdd77fe53b2cd5dd05e7742a56f342e996fb2ef8` |
| `recursos/icones/trash-2.svg` | Lucide, via PdfCraft | ISC | `6758190a97e7cd6b857e0cf244130726265643a5adfffe3df1ace2792e1ecd16` |
| `recursos/icones/triangle-alert.svg` | Lucide, via PdfCraft | ISC | `55aa37e0b73e7f8cd906952dbdeb96283c6595ca64aba240a17f3455cb989114` |
| `recursos/icones/undo-2.svg` | Lucide 1.94.0 | ISC | `a6619b53dbee1091d81dd2fea1ae5e4b76c5345e2984ef9e76f8299da4506b76` |
| `recursos/icones/upload.svg` | Lucide 1.94.0 | ISC | `42816ee1fa0e9d3b82272a97615c1e562b0e9de64780ebf21963bc1db0ceffd1` |
| `recursos/icones/wifi-off.svg` | Lucide 1.94.0 | ISC | `318b290106e55c3505933f434d3663524206c7a44165a89508774fba4fdbaadd` |
| `recursos/icones/x.svg` | Lucide 1.94.0 | ISC | `4a9cdab38fbb96162e7dace28e33f4ca0e49d8963a6162abc3d4691b7d675117` |
