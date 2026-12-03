# SmartPPTX v2

Gör om en PowerPoint-presentation, en PDF eller en mapp med bilder till en
MP4-video som går att spela från USB på en TV. Byggd i Rust med ett mörkt,
enkelt gränssnitt ([egui](https://github.com/emilk/egui)).

Det här är en nystart efter v1 (Python/PyQt). Raspberry Pi-stödet är borttaget.

## Installation

SmartPPTX installeras inte på vanligt sätt. Det är en mapp som du packar upp
och kör direkt.

1. **Ladda ner** senaste `SmartPPTX-<version>-x64.zip` under
   [Releases](https://github.com/Chaghan21/SmartPPTX/releases).
2. **Packa upp** zip-filen: högerklicka på den → *Extrahera alla…* →
   *Extrahera*. Starta inte programmet inifrån zip-filen, för då hittar det
   inte `ffmpeg.exe`.
3. **Flytta mappen** `SmartPPTX` dit du vill ha den, t.ex.
   `C:\Users\<namn>\Program\SmartPPTX`. Låt filerna i mappen ligga kvar
   tillsammans: `ffmpeg.exe` måste finnas bredvid `SmartPPTX-x64.exe`.
4. **Starta** `SmartPPTX-x64.exe`. Programmet är inte signerat, så Windows
   SmartScreen kan varna första gången. Välj då *Mer information* → *Kör ändå*.
   Det behövs bara en gång.
5. **Genväg (valfritt):** högerklicka på `SmartPPTX-x64.exe` → *Visa fler
   alternativ* → *Skicka till* → *Skrivbord (skapa genväg)*. För att få den i
   Start-menyn: högerklicka → *Fäst på Start*.
6. **PowerPoint-filer (valfritt):** för att göra video av `.pptx` behövs
   Microsoft PowerPoint eller [LibreOffice](https://www.libreoffice.org)
   installerat. PDF och bilder fungerar utan.

**Uppdatera:** ladda ner den nya zip-filen och ersätt den gamla mappen.
Inställningarna finns kvar.

**Avinstallera:** ta bort mappen `SmartPPTX` (och eventuell genväg).
Inställningarna ligger i `%APPDATA%\SmartPPTX`, som också kan tas bort.

Vad som är nytt står i [CHANGELOG.md](CHANGELOG.md).

## Systemkrav

- **64-bitars Windows 10 eller 11 (x64).** Exe-filen heter `SmartPPTX-x64.exe`.
  32-bitars Windows stöds inte.
- ARM-datorer (Windows 11 på t.ex. Snapdragon) bör fungera via Windows
  x64-emulering. Det är inte testat än.
- Gränssnittet ritas med DirectX 12 via wgpu, som har en mjukvarureserv i Windows.
- **Presentationer** kräver installerad Microsoft PowerPoint (skrivbordsversionen)
  eller LibreOffice. Utan dem visar appen bara PDF och bilder.
  PDF och bilder kräver inget extra.

## Funktioner

- **Källa:** `.pdf` eller bilder (`png, jpg, bmp, webp, tif`). Med PowerPoint
  eller LibreOffice installerat även `.pptx/.ppt/.pptm/.ppsx/.odp`. Välj via
  knappar, dra och släpp i fönstret eller skicka filer som argument till exe-filen.
- **Dolda bilder** i PowerPoint hoppas över.
- **Bildlista** med miniatyrbilder och naturlig sortering (bild2 före bild10).
  Dra en rad för att ändra ordning (listan rullar vid kanten), eller använd
  knapparna för upp, ned och ta bort.
- **Ljud (valfritt):** lägg på en ljudfil (`mp3, m4a, aac, wav, flac, ogg, opus,
  wma, aiff`), t.ex. bakgrundsmusik. Är ljud och bildspel olika långa kan ljudet
  upprepas, spelas en gång och sedan vara tyst, eller styra visningstiden så att
  bildspelet blir lika långt som ljudet. Ljudet tonas ut i slutet om man vill och
  kodas som AAC-LC stereo 48 kHz, som alla TV-apparater klarar. Utan ljudfil blir
  videon tyst som tidigare.
- **Mål:** USB-minnen hittas automatiskt (namn, filsystem, ledigt utrymme).
  Man kan också välja valfri mapp.
- **Mata ut USB-minnet** säkert när videon är klar, automatiskt (val under
  "Spara till") eller med en knapp. Samma som "Mata ut" i Utforskaren: säger
  Windows nej för att ett program har filer öppna på minnet, visas vilket.
- **Skärmprofiler:**

  | Profil | Upplösning | H.264 |
  |---|---|---|
  | Modern TV | 1920×1080, 30 fps | High@4.1 |
  | Äldre TV | 1280×720, 25 fps | Main@3.1 |
  | 4K-TV | 3840×2160, 30 fps | High@5.1 |

  Alla profiler ger `yuv420p` i TV-omfång, BT.709 och `+faststart`.
- **15 övergångar** med animerad förhandsvisning, plus inställbar visningstid och övergångstid.
- **Förlopp och Avbryt.** Avbryt dödar ffmpeg/PowerPoint-processen direkt.
- Inställningarna sparas mellan körningar.

## Hur det fungerar

```
källa ──► bilder i temp-mapp ──► ffmpeg (filtergraf) ──► temp.mp4 ──► USB:\<namn>.mp4
```

| Steg | Teknik | Extra storlek |
|---|---|---|
| PowerPoint → PNG | Installerad PowerPoint, styrd direkt från Rust via COM (ingen PowerShell). Reserv: installerad LibreOffice → PDF | 0 MB |
| PDF → PNG | Windows inbyggda PDF-motor (`Windows.Data.Pdf`) | 0 MB |
| Bilder (+ ljud) → MP4 | Egen minimal `ffmpeg.exe` (libx264, AAC, `xfade`/`concat`), byggd i GitHub Actions | ~7 MB |

Videon kodas i en temp-mapp och kopieras sedan till USB-minnet
(`.part` → byt namn). En avbruten körning lämnar därför ingen trasig fil.
Är målet FAT32 och videon över 4 GB får man ett tydligt fel.

Tidsmodell: varje bild står helt still i *visningstiden* och övergången
läggs mellan bilderna. Total längd = n·visning + (n−1)·övergång.

## Storlek jämfört med v1

| | v1 (Python) | v2 (Rust) |
|---|---|---|
| Programmet | PyInstaller + PyQt6 + PyMuPDF | **8 MB** exe |
| Office-konvertering | LibreOffice buntad (566 MB) | använder installerad PowerPoint (0 MB) |
| ffmpeg | 95 MB | **7 MB** (eget minimalt bygge, se [tools/README.md](tools/README.md)) |
| **Totalt** | **~700 MB** | **~16 MB** |

## Bygga

Krav:

1. **Rust**: <https://rustup.rs>. Prototypen är byggd med `stable-x86_64-pc-windows-gnu`.
2. **dlltool + as** (bara för GNU-toolchain): packa upp `as.exe`, `dlltool.exe`
   och deras DLL:er från [WinLibs](https://winlibs.com) till
   `%USERPROFILE%\mingw64\bin` (ca 7 MB). Med MSVC-toolchain (Visual Studio C++)
   behövs inte detta.
3. **ffmpeg.exe** i `tools/`: kör `.\tools\fetch-ffmpeg.ps1` (se [tools/README.md](tools/README.md)).

```powershell
.\build.ps1 -Run     # starta i debug-läge
.\build.ps1 -Test    # tester + release-bygge -> dist\SmartPPTX\SmartPPTX-x64.exe
```

### Tester

```powershell
cargo test                       # enhetstester (tidsmodell, filtergraf, ljud, filnamn, sortering)
$env:SMARTPPTX_E2E = "C:\testmapp"; cargo test e2e -- --ignored --nocapture
```

Helhetstestet (`e2e`) kör hela kedjan för PPTX, PDF och en bildmapp mot riktiga
filer. Mappen ska innehålla `Testpresentation.pptx`, `Testdokument.pdf` och en
undermapp med bilder. Videorna skrivs till `<mapp>\out`. Med
`SMARTPPTX_E2E_AUDIO=<ljudfil>` får alla videor ljud.

`SMARTPPTX_NO_OFFICE=1` får appen att bete sig som om varken PowerPoint eller
LibreOffice fanns. Det är användbart för att testa hur appen ser ut på en dator
utan Office.

## Kodstruktur

| Fil | Ansvar |
|---|---|
| `src/main.rs` | Start, fönster, fönsterikon |
| `build.rs` | Bäddar in ikon (`assets/icon.ico`) och versionsinfo (från `Cargo.toml`) i exe-filen, utan resurskompilator |
| `src/app.rs` | Gränssnitt, tema, tillstånd |
| `src/preview.rs` | Animerad förhandsvisning av övergångar |
| `src/thumbs.rs` | Miniatyrbilder via Windows (samma som Utforskaren), i bakgrundstråd |
| `src/pipeline.rs` | Bygget i bakgrundstråd: källa → video → USB |
| `src/convert.rs` | PowerPoint/PDF/bilder → numrerade bildfiler |
| `src/audio.rs` | Valfritt ljud: format, längd, ljudfilter, visningstid efter ljudet |
| `src/encode.rs` | ffmpeg-argument och filtergraf (enhetstestad) |
| `src/process.rs` | Dolda underprocesser med avbryt och radvis utdata |
| `src/drives.rs` | USB-enheter via Win32 |
| `src/eject.rs` | Säker utmatning av USB-minnet (SetupAPI + `CM_Request_Device_EjectW`) |
| `src/profiles.rs` | Skärmprofiler |
| `src/transitions.rs` | Övergångar |
| `src/tools.rs` | Hittar ffmpeg, PowerPoint och LibreOffice |
| `src/powerpoint.rs` | Exporterar bilder ur PowerPoint via COM |
| `src/screen.rs` | Placerar fönstret inom skärmens användbara yta vid start |

## Skapa en release

1. Höj `version` i `Cargo.toml` (den hamnar i exe-filens versionsinformation).
2. Lägg till ett avsnitt `## <version>` överst i `CHANGELOG.md`.
3. Committa, tagga och pusha:

   ```powershell
   git tag v1.0.0
   git push origin master v1.0.0
   ```

Workflowen `release` (`.github/workflows/release.yml`) kör testerna, bygger
exe-filen på en Windows-maskin hos GitHub, packar den med ffmpeg från grenen
`ffmpeg-bin` och licenserna till en zip och skapar releasen med texten ur
`CHANGELOG.md`. Taggen måste stämma med versionen i `Cargo.toml`.

## Licens

SmartPPTX är fri programvara under [MIT-licensen](LICENSE). Den medföljande
`ffmpeg.exe` (med x264) är ett separat program under GPL v2 eller senare. Dess
licenser och källhänvisningar ligger i mappen `ffmpeg-licens` och beskrivs i
[tools/README.md](tools/README.md).
