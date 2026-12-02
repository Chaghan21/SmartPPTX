# tools/

Här ligger `ffmpeg.exe` under utveckling. Binärerna i mappen är git-ignorerade.

## Hämta ffmpeg

SmartPPTX använder en egen, minimal ffmpeg som byggs i GitHub Actions
(workflowen `ffmpeg`, skriptet [`ffmpeg/build.sh`](../ffmpeg/build.sh)).
Den innehåller bara det appen behöver och är en bråkdel av storleken på
vanliga ffmpeg-byggen.

```powershell
.\tools\fetch-ffmpeg.ps1
```

Skriptet hämtar grenen `ffmpeg-bin` och lägger `ffmpeg.exe`, `BUILDINFO.txt`
och licensfilerna här. Workflowen körs automatiskt när `ffmpeg/` ändras, eller
manuellt under fliken Actions på GitHub.

Vill du bygga själv: kör `ffmpeg/build.sh` i WSL/Ubuntu
(`sudo apt install mingw-w64 nasm make pkg-config`).

## Var appen letar

1. Miljövariabeln `SMARTPPTX_FFMPEG`
2. `ffmpeg.exe` bredvid `SmartPPTX-x64.exe`
3. `tools/ffmpeg.exe` i exe-mappen eller någon föräldramapp (därför hittas den härifrån vid `cargo run`)
4. `PATH`

Krav om du använder en annan ffmpeg: version 7 eller senare (för `-/filter_complex`),
libx264 och filtren `xfade`, `scale`, `pad`, `concat` och `fps`. För ljud även
AAC-kodaren och filtren `aformat`, `apad`, `atrim`, `afade` och `asetpts`.

## Licens

ffmpeg med libx264 är GPL v2 eller senare. Delas appen med andra ska
licensfilerna och `BUILDINFO.txt` följa med ffmpeg.exe. Källkoden pekas ut i
BUILDINFO.txt, och bygget återskapas med `ffmpeg/build.sh`.
