# Help articles

The articles behind every **Learn more** link live in their own public repository, robbendana/VectoBots-Help, published with GitHub Pages at the address set in `MB.helpBase` (web/controls.js). English at `/<topic>/`, Spanish at `/es/<topic>/`.

`topics.txt` lists the topic names the app links to. The check `tests/e2e/learn-more.js` fails if a link in Settings points at a topic that is not in this list. Add a topic here and write its two articles in the help repository when a new Learn more link is added.
