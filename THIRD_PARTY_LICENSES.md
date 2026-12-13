# Third-party artwork

[Twemoji v17.0.3](https://github.com/jdecked/twemoji/tree/v17.0.3/assets/svg)
by Twitter, Jason Sofonia, Justine De Caires and other Twemoji contributors
is licensed under [Creative Commons Attribution 4.0 International](https://creativecommons.org/licenses/by/4.0/).
The [full license text](assets/LICENSE-GRAPHICS) is included.

The offline catalog contains the original SVG files, losslessly compressed
and indexed by Unicode sequence. The rendered examples adapt this artwork
into rotating monochrome ASCII reliefs. The source code license does not
replace the artwork license.

When sharing an animation, credit the artwork and indicate the changes.
For example:

> Adapted from [Twemoji](https://github.com/jdecked/twemoji) by Twitter and
> contributors ([CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)).
> Converted to animated ASCII art with ascii-emoji.

## Rebuilding the catalog

Run `python tools/import_twemoji.py` with Python 3.10+ to download and verify
the pinned source archive and Unicode 17 test data. This checks every
listed sequence before writing the catalog. The application and normal
builds do not require Python or a network connection to load the artwork.

## Bitmap type

Exports use the public domain VGA glyphs from [font8x8](https://github.com/saibatizoku/font8x8-rs). The Rust library carries the following notice.

MIT License

Copyright (c) 2017 Joaquin Rosales <globojorro@gmail.com>

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
