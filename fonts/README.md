# Bundled Arabic faces

Two static faces live here so the app builds and runs without any external font
checkout or network access.

| File | Family | Style | sha256 |
| --- | --- | --- | --- |
| `Cairo-Regular.ttf` | Cairo | Regular (wght 400, slnt 0) | `f4669b15cd92a4088af4b8e6761b9f938320d69177d95232d18c50b8c743b357` |
| `NotoNaskhArabic-Regular.ttf` | Noto Naskh Arabic | Regular (wght 400) | `b8ed4f4941cf8a4b2476822d6ba23aff2f6f52ea73b406cb095061cf06876d26` |

Both are licensed under the SIL Open Font License 1.1. The licence texts sit next
to the fonts: `Cairo-OFL.txt` and `NotoNaskhArabic-OFL.txt`. Ship them with any
build that embeds the fonts.

Source: [google/fonts](https://github.com/google/fonts) at
`7085eb89a950e85db5b166b7a58d414544b4140c`, families `ofl/cairo` and
`ofl/notonaskharabic`. These are static instances of the variable faces in that
commit, made with fontTools 4.65.0 `varLib.instancer` (`wght=400`, Cairo also
`slnt=0`, `updateFontNames=False`), because the family's embedding path rejects
variable fonts. The licence texts are the ones shipped with those families at the
same commit.

`Cairo-OFL.txt` uses CRLF line endings, as upstream ships it. Keep them if you
copy or regenerate the file.
