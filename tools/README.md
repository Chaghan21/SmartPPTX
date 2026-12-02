# tools/

Lägg `ffmpeg.exe` här under utveckling. Mappen är git-ignorerad.

SmartPPTX letar efter ffmpeg i den här ordningen:

1. Miljövariabeln `SMARTPPTX_FFMPEG`
2. `ffmpeg.exe` bredvid `SmartPPTX.exe`
3. `tools/ffmpeg.exe` i exe-mappen eller någon föräldramapp (därför hittas den härifrån vid `cargo run`)
4. `PATH`

Krav på ffmpeg: libx264 och filtren `xfade`, `scale`, `pad`, `concat` och `fps`.
"Essentials"-bygget från gyan.dev räcker (ffmpeg 7 eller senare, för `-/filter_complex`).
