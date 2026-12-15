# AstroWerk

AstroWerk ist ein eigenständiger Editor für astronomische Einzelbilder unter macOS und Windows. Die Rust-Version hat eine deutsche Oberfläche und verarbeitet Bilder lokal. Sie startet mit einer simulierten Jupiteraufnahme, an der sich alle Werkzeuge ausprobieren lassen.

[Installationspakete](https://github.com/bjoernwemhoener-tech/AstroWerk/releases) · [Fehler melden](https://github.com/bjoernwemhoener-tech/AstroWerk/issues) · [English overview](#english-overview) · [MIT-Lizenz](LICENSE)

![AstroWerk mit Jupiter, RGB-Histogramm und Reglern für Wavelets und Deconvolution](assets/preview.png)

## Installation

Die Rust-Portierung ist eine **Alpha-Version**. Bitte verwende für erste Versuche Bildkopien und bewahre die Originaldaten auf.

| System | Datei unter Releases | Installation |
| --- | --- | --- |
| macOS ab 14, Apple Silicon und Intel | `macOS-Universal.dmg` | DMG öffnen und **AstroWerk Rust** in den Ordner **Programme** ziehen. Die bisherige Swift-App kann parallel installiert bleiben. |
| Windows 10 oder 11, x64 | `Windows-x64-Setup.exe` | Setup starten und danach AstroWerk über das Startmenü öffnen. Die Installation gilt für das aktuelle Benutzerkonto. |

Die Mac-App hat eine lokale Ad-hoc-Signatur und keine Apple-Notarisierung. Der Windows-Installer ist unsigniert. Das System kann beim Start warnen oder ihn blockieren. Zu jedem Release gehört eine Datei mit SHA-256-Prüfsummen.

## Ein Bild bearbeiten

1. **Öffnen** oder ein Bild ins Fenster ziehen. Zum Testen auf dem Beispielbild direkt **Planet** wählen.
2. Unter **Bild** bei Bedarf drehen, spiegeln oder einen Ausschnitt aufziehen. Die freie Drehung behält die Bildgröße bei und kann schwarze Ecken erzeugen.
3. Bei ungleichmäßigem Himmel unter **Bild → Hintergrundgradient** zunächst **Linear** ausprobieren. Für eine manuelle Korrektur **Messpunkte setzen** wählen und mindestens drei Stellen auf freiem Himmel über das Bild verteilen. Das quadratische Modell braucht mindestens sechs. Sterne und Nebel aussparen. Ein erneuter Klick entfernt einen Messpunkt.
4. Unter **Schärfen** feine Details mit den ersten der sechs Wavelet-Regler hervorheben. Für Richardson–Lucy-Deconvolution mit wenigen Iterationen beginnen. Bei hellen Rändern die Stärke reduzieren.
5. Unter **Tonwerte** den Schwarzpunkt im Bild messen und den Weißpunkt am Histogramm prüfen. Gamma und HDR regeln die Helligkeitsverteilung. HDR arbeitet mit einem Einzelbild. **Kurven** bietet eine Gesamtkurve und eigene Kurven für Rot, Grün und Blau.
6. Unter **Farbe** Sättigung, Wärme und RGB-Balance anpassen. Farbsäume lassen sich durch Verschieben des roten oder blauen Kanals relativ zu Grün korrigieren.
7. **Vergleich** wählen und die Trennlinie ziehen. Beide Seiten zeigen denselben Bildausschnitt. **Exportieren** speichert das Ergebnis in voller bearbeiteter Auflösung. Die Dateiendung bestimmt das Format.

**Vorgabe sichern** speichert einen Satz Filtereinstellungen auf dem Gerät. Zuschnitt, Drehung und Hintergrundmodell bleiben bildbezogen.

| Tastenkürzel | Aktion |
| --- | --- |
| ⌘/Strg + O | Öffnen |
| ⌘/Strg + S | Exportieren |
| ⌘/Strg + Z | Rückgängig |
| ⌘/Strg + Umschalt + Z | Wiederholen |
| ⌘/Strg + D | Vergleich umschalten |
| Esc | Aktuelles Werkzeug verlassen |

## Bildformate und Grenzen

* Intern arbeitet AstroWerk mit 16 Bit pro RGB-Kanal. TIFF, PNG und FITS werden mit 16 Bit ausgegeben, JPEG mit 8 Bit.
* FITS unterstützt unkomprimierte Primärbilder mit einer oder drei Ebenen und BITPIX 8, 16, 32, −32 oder −64. Die Anwendung berücksichtigt BSCALE und BZERO und skaliert Werte bei Bedarf auf den Arbeitsbereich. FITS-Exporte enthalten drei RGB-Ebenen.
* Beim Export gehen ursprüngliche Metadaten, Farbprofile und WCS-Koordinaten verloren. Für photometrische Messungen die Originaldaten verwenden.
* Maximal 48 Megapixel. Große Bilder und viele Iterationen benötigen viel Arbeitsspeicher und Rechenzeit. Bei großen Dateien ist die Vorschau verkleinert.
* Die Alpha bearbeitet Einzelbilder. Videostacking, Kalibrierung und das Zusammenfügen von Belichtungsreihen sind nicht enthalten.

## Selbst kompilieren

Benötigt werden eine aktuelle stabile Rust-Toolchain und die Entwicklungswerkzeuge des Betriebssystems. Unter macOS sind das die Xcode Command Line Tools, unter Windows die Visual Studio C++ Build Tools mit Windows SDK.

```sh
git clone https://github.com/bjoernwemhoener-tech/AstroWerk.git
cd AstroWerk
cargo test --locked
cargo run --release --locked
```

Eine Datei lässt sich auch direkt verarbeiten. Der Ausgabepfad muss frei sein. Das optionale Profil heißt `planet` oder `moon`.

```sh
cargo run --release --locked -- assets/jupiter.jpg jupiter.tif planet
```

### Installationspakete erstellen

Zusätzlich wird Python 3 benötigt. Die Pakete landen in `dist/`.

* **macOS** mit beiden Rust-Zielplattformen über `rustup target add aarch64-apple-darwin x86_64-apple-darwin` vorbereiten, dann `./packaging/macos.sh` ausführen. Für den eigenen Prozessortyp genügt `./packaging/macos.sh --native`.
* **Windows** mit Inno Setup 6 ab Version 6.3 in PowerShell über `./packaging/windows.ps1` bauen.
* Der [Release-Workflow](.github/workflows/release.yml) testet beide Plattformen, erstellt die Pakete und veröffentlicht sie gemeinsam als Vorabversion, wenn ein Tag der Form `v<Version aus Cargo.toml>` gepusht wird.

## English overview

AstroWerk is an independent Rust desktop editor for astronomical still images. The UI is in German. Download the [macOS Universal DMG or Windows x64 installer](https://github.com/bjoernwemhoener-tech/AstroWerk/releases). This alpha uses an ad-hoc signature on macOS and an unsigned installer on Windows.

Try **Planet** on the simulated Jupiter image and drag the **Vergleich** divider to compare the result. Tools include six wavelet scales, Richardson–Lucy deconvolution, single-image HDR, levels, RGB curves, channel alignment, gradient removal and geometric adjustments. Use **Exportieren** to save a copy. Keep your original files. FITS data is mapped to 16-bit RGB and metadata is discarded on export.

## Lizenz

AstroWerk steht unter der [MIT-Lizenz](LICENSE). Das Projekt enthält die eigenständige Rust-Implementierung und ein simuliertes Beispielbild. Die verwendeten Bibliotheken unterliegen ihren jeweiligen Lizenzen. Die Pakete enthalten Hinweise dazu in `THIRD-PARTY.txt`.
