# modelgen

Builds `model/bangla.model`, the data behind the engine: a 160,000-word lexicon, word-sequence
statistics, a model of how people romanise Bangla, and one of how Bangla words are spelled.

```sh
python tools/modelgen/prepare.py data                                  # download and clean, once
cargo run --profile tool -p modelgen -- build data model/bangla.model  # about 20 seconds
cargo run --profile tool -p modelgen -- eval data model/bangla.model   # how good is it?
cargo run -p xtask                                                     # tell the web app
```

`eval ... --show` lists mistakes, `try model/bangla.model "আমার " nam` shows the candidates for one word, and
`TUNE=1` evaluates on the half of the test pairs reserved for tuning. The Wikipedia dump is replaced
upstream now and then, so a rebuilt model will differ slightly from the committed one.

## Data

| Source | Used for | Terms stated by the source |
|---|---|---|
| [Aksharantar](https://huggingface.co/datasets/ai4bharat/Aksharantar) (AI4Bharat; includes Dakshina) | romanisation pairs | CC BY 4.0 (manual), CC0 (mined) |
| [Bangla Wikipedia](https://dumps.wikimedia.org/) | word statistics | CC BY-SA |
| [OpenSubtitles v2024](https://opus.nlpl.eu/OpenSubtitles-v2024.php) via OPUS | word statistics | asks for a link to [opensubtitles.org](http://www.opensubtitles.org/) |
| GlobalVoices, Tatoeba, QED, CCAligned via [OPUS](https://opus.nlpl.eu/) | word statistics | see each corpus' page |

The model holds counts and probabilities for single words and for pairs and triples of words, not
the texts. Nothing in it comes from the dictionary of the previous version of this project.
