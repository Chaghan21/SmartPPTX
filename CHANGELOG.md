# Ändringslogg

## 1.0.0

Första releasen av SmartPPTX v2: en ny, mindre app skriven i Rust som gör om
presentationer, PDF:er och bilder till MP4-video för TV via USB.

**Ladda ner** `SmartPPTX-1.0.0-x64.zip`, packa upp mappen och starta
`SmartPPTX-x64.exe`. Ingen installation behövs. Programmet är inte signerat,
så Windows SmartScreen kan varna första gången: välj *Mer information* →
*Kör ändå*.

### Funktioner

- **Källa:** PDF, bilder (png, jpg, bmp, webp, tif) eller en bildmapp. Med
  PowerPoint eller LibreOffice installerat även pptx/ppt/pptm/ppsx/odp; dolda
  bilder hoppas över. Välj med knappar eller dra och släpp i fönstret.
- **Bildlista** med miniatyrbilder. Dra en rad för att ändra ordning.
- **Ljud (valfritt):** mp3, m4a, aac, wav, flac, ogg, opus, wma eller aiff.
  Upprepa ljudet, spela det en gång, eller anpassa visningstiden så att
  bildspelet blir lika långt som ljudet. Uttoning i slutet.
- **Skärmprofiler** för modern TV (1080p), äldre TV (720p) och 4K, med
  TV-säker H.264 (yuv420p, BT.709).
- **14 övergångar** med animerad förhandsvisning, valbar visnings- och
  övergångstid.
- **USB-minnen** hittas automatiskt med namn, filsystem och ledigt utrymme.
  Varning om videon inte får plats på FAT32. Minnet kan matas ut säkert när
  videon är klar.
- Mörkt gränssnitt som minns inställningarna mellan körningar.

### Krav

- 64-bitars Windows 10 eller 11. ARM-datorer bör fungera via x64-emulering
  (ej testat).
- Presentationsfiler kräver PowerPoint eller LibreOffice. PDF och bilder
  fungerar utan.

### Storlek

Cirka 16 MB uppackat (app 8 MB + egen minimal ffmpeg 7 MB), jämfört med
cirka 700 MB för v1.

### Licens

Medföljande `ffmpeg.exe` (med x264) är GPL v2 eller senare. Licenser och
källhänvisningar finns i mappen `ffmpeg-licens`.
