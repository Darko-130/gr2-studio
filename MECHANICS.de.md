# Regelblatt von GR2 Studio

[English](MECHANICS.md) · **Deutsch**

Alle Adressen gehören zur 64-Bit-Bibliothek `granny2_x64.dll` (Version 2.11.8, Basis 0x180000000).
„Header“ meint die mitgelieferte C-Headerdatei, „Beispiele“ die GR2-Dateien aus dem Paket.
Werte ohne Fundstelle sind mit *geschätzt* oder *eigene Wahl* gekennzeichnet.

## 1. Dateirahmen (0x18002f6d0, 0x18002eb20, 0x18002d5f0, 0x18002d910, 0x18002d4e0)

| Versatz | Inhalt |
|---|---|
| 0 | Kennung, 16 Byte; legt Bytefolge und Zeigerbreite fest (Tabelle bei Dateiversatz 0x8fc50) |
| 16 | Größe des Kopfes samt Abschnittstabelle, Packform, 2 Wörter leer |
| 32 | Version, Gesamtgröße, Prüfsumme, Versatz der Abschnittstabelle (ab 32 gezählt), Anzahl Abschnitte |
| 52 | Verweis auf die Wurzelbeschreibung (Abschnitt, Versatz), Verweis auf das Wurzelobjekt |
| 68 | Kennzahl des Dateiaufbaus, 4 freie Kennzahlen; ab Version 7 Prüfsumme der Textdatei und 3 leere Wörter |

- Kopf: 72 Byte in Version 7, 56 Byte in Version 6. Danach 44 Byte je Abschnitt.
- Prüfsumme (0x1800272a0): CRC-32 mit Polynom 0xEDB88320, Start und Ende invertiert, über alles hinter dem Kopf. An allen Beispielen bestätigt.
- Abschnitt: Packverfahren, Versatz, Größe gepackt, Größe entpackt, Ausrichtung, Beginn der 16-Bit-Werte, Beginn der 8-Bit-Werte, Zeigertabelle (Versatz, Anzahl), Tabelle gemischter Zahlenbreiten (Versatz, Anzahl).
- Zeigertabelle: 12 Byte je Eintrag = Stelle im Abschnitt, Zielabschnitt, Zielversatz.
- Tabelle gemischter Breiten: 16 Byte = Anzahl, Versatz, Verweis auf die Beschreibung. Nur beim Wechsel der Bytefolge nötig.
- 8 Standardabschnitte: Haupt, starre Punkte, starre Indizes, verformbare Punkte, verformbare Indizes, Texturen, Entbehrliches (Beschreibungen), nicht geladen.
- Typbeschreibung: 32 Byte je Feld bei 32 Bit, 44 bei 64 Bit: Art, Name, Zieltyp, Anzahl, 3 Zusatzwörter, reserviert. Felder liegen lückenlos hintereinander.
- Ausgelagerte Texte (0x18005f1a0): Ist die Prüfsumme der Textdatei nicht 0, stehen statt Textzeigern Nummern in der Datei; die passende `.gsd` trägt dieselbe Prüfsumme.
- Feldnamen in der Datei weichen vom Header ab: `Transform`, `InverseWorldTransform`, `Map`, `AccumulationFlags`. `Indices16` ist als int16 beschrieben, gemeint sind 0…65535. Quelle: statische Beschreibung ab 0x1800b4300; der Export dieses Programms ist damit zeilengleich.

## 2. Packverfahren

| Nr. | Name | Stand |
|---|---|---|
| 0 | keine | lesen und schreiben |
| 1 | Oodle0 | nicht unterstützt, kommt in keinem Beispiel vor |
| 2 | Oodle1 | lesen, an allen Beispielen bestätigt |
| 3, 4 | BitKnit, BitKnit2 | lesen, nur mit selbst gebauten Daten geprüft (kein Beispiel vorhanden) |

**Oodle1** (0x18004df90; Schritt 0x180078ec0; Modelle 0x18007f6b0, 0x18007f2e0, 0x18007f9e0, 0x18007fb40; Bereichskodierer 0x180077f10, 0x180078350, 0x1800780b0, 0x180078080)
- 36 Byte Vorspann: drei Stufen (32-, 16-, 8-Bit-Bereich) zu je drei Wörtern.
- 4 Wertemodelle, gewählt nach Ausgabeposition modulo 4; 65 Längenmodelle, gewählt nach der vorigen Länge.
- Lange Wiederholungen: 128, 192, 256, 512 Byte (0x1800b8bd8).

**BitKnit** (0x180077bb0, 0x180075250, 0x180074f40, 0x180074680; Modelle 0x1800770f0, 0x180077580)
- Kennwort 0x75B1, Blöcke zu 64 KiB, zwei verschränkte rANS-Zustände, 15-Bit-Häufigkeiten.
- Anpassung alle 0x400 Zeichen, Schritt 0x1F, Zuschläge 0x2D5, 0x3D9, 0x3EC (0x180073f30, 0x1800741c0, 0x180074080).

## 3. Animationskurven (Formattabelle 0x1800b08e8, 19 Formen)

- Knotenabstand der 8/16-Bit-Formen: `1 / Gleitkommazahl(gespeicherte 16 Bit · 65536 als Bitmuster)`.
- Drehungen (Formen 8 und 9: 0x180027390, 0x180027780): drei Werte zu 15 bzw. 7 Bit plus Vorzeichen- und Positionsbits. `Wert · Maßstab / (32767 bzw. 127) + Versatz`; die vierte Größe folgt aus der Länge 1.
- 16 Wertebereiche für Drehungen (0x180093590): Maßstäbe √2, √2/2, √2/4, √2/8; Einträge 8–15 mit umgekehrtem Vorzeichen.
- Weitere Formen: 0x180005e80 (beliebige Dimension), 0x180009b80 (Skalierung), 0x18000c5e0 (Position auf einer Geraden).

**Auswertung** (0x18001c6c0, 0x18001c4d0)
- Knotensuche (0x18000d410, 0x180035040): erster Knoten hinter der Zeit, höchstens der letzte.
- Grad 0 bis 3 als B-Spline; quadratisch 0x18001a1b0, kubisch 0x18001b320.
- Schleife (0x18001beb0): Der letzte Knoten gilt als erster der nächsten Runde. Doppelte Endknoten rückt das Original um 0,00001 s auseinander, um nicht durch null zu teilen; hier liefert der Sonderfall denselben Wert.
- Benachbarte Drehungen werden vor dem Mischen in dieselbe Halbkugel gelegt (0x180044680), das Ergebnis wird auf Länge 1 gebracht.
- Knochenspur (0x18006b420): Drehung, Position, Skalierung/Scherung. Fehlt die Spur, gilt die Ruhehaltung.

## 4. Skelett und Verformung

- Knochenmatrix (0x180001090) = Verschiebung · Drehung · (Skalierung samt Scherung).
- Weltmatrix = Startposition · Elternkette. Ohne Startposition sind manche Beispiele um Meter verschoben.
- In Ruhe zählt die Startposition des Modells. Bewegt eine Animation den Wurzelknochen, zählt stattdessen die ihrer Spurgruppe: Die des Modells steckt schon in der Wurzelspur. Wirken beide, liegen Tiere wie Tiger, Löwe und Pferd auf der Seite.
- Punkt = Summe über bis zu 4 Knochen: Gewicht · Weltmatrix · inverse Ruhematrix · Punkt. Gewichte sind Bytes, Summe 255.
- Knochennamen unterscheiden Groß- und Kleinschreibung (Beispiel: „L_Toe“ und „L_toe“); Spuren sind byteweise sortiert.
- Achsen (0x180014070): Ziel = [rechts oben hinten]Ziel · [rechts oben hinten]Dateiᵀ · (Einheiten Ziel / Einheiten Datei), Ursprung vorher abziehen.
- Blender: rechts X, oben Z, hinten −Y, 1 Einheit = 1 Meter.

## 5. Texturen

| Kodierung | Inhalt | Stand |
|---|---|---|
| 1 | Rohdaten mit freier Bitaufteilung | lesen, schreiben (RGBA, 8 Bit) |
| 2 | S3TC: 0 und 1 = DXT1, 2 = DXT3, 3 = DXT5 | lesen |
| 3 | Bink (0x180015320) | nicht unterstützt |
| 4 | YCoCg in DXT5: Alpha = Helligkeit, Rot = Co, Grün = Cg | lesen |

Texturkoordinaten zählen in der Datei von oben, in Blender von unten (v → 1 − v).

## 6. Export dieses Programms

- Version 7, 32 Bit, ungepackt, Kennzahl 0x80000039, 8 Abschnitte, Kopf 456 Byte.
- Bewegungen als Grad-1-Kurven mit Gleitkommawerten. Bilder, die auf der Geraden zwischen ihren Nachbarn liegen, entfallen.
- Toleranzen (*eigene Wahl*): Position 0,00001 m, Drehung 0,00002, Skalierung 0,0001; höchstens 240 Bilder je Strecke.
- Höchstens 4 Gewichte je Punkt; Bilder werden unkomprimiert eingebettet.

## 7. Fenster

- Aus dem Handbuch des Original-Viewers: Reiter oben, Listen unten, Knopfleiste rechts, Statuszeile; linke Maustaste = Betriebsart, Mitte = verschieben, Rad = Zoom, Alt-Kombinationen, W A S D und R F; Klick auf Animation spielt, Klick auf Netz blendet um.
- *Geschätzt*: Bildwinkel 45°, 0,008 rad je Bildpunkt beim Drehen, Zoom 0,0022 je Radeinheit, Beleuchtung.
- *Eigene Wahl*: Farben und Fensterrahmen, Beispielfigur mit drei Bewegungen, Speichern als GR2, Einrichten des Blender-Plugins.

## 8. Geprüft

- 33 von 34 GR2-Beispielen lesen, neu schreiben, wieder lesen: Inhalt gleich. Datei 34 braucht eine Textdatei, die dem Paket fehlt.
- Ruhehaltung aller Skelette gegen die gespeicherten inversen Matrizen: Abweichung höchstens 0,008 Dateieinheiten.
- Blender 4.0.2 unter Linux, 8 Beispielfälle: Import weicht höchstens 0,00006 m vom Rust-Kern ab, Rundreise Export und Import höchstens 0,00002 m. Eine in Blender gebaute Szene höchstens 0,0006 m (Gewichte als Bytes).
- Zufällig beschädigte Dateien: rund 4200 Versuche ohne Absturz.

## 9. Offen

- Die Originalbibliothek wurde nicht ausgeführt; ob sie die exportierten Dateien annimmt, ist nicht praktisch geprüft.
- BitKnit, Big-Endian-Dateien und das Plugin unter Windows sowie in anderen Blender-Versionen sind ungetestet.
- Nicht nachgebaut: Zustandsmaschinen (GState), die meisten Stapelwerkzeuge, Bink-Texturen, Oodle0.

## Für Blender speichern (GLB) und Bilder neben der Datei (*eigene Zugabe, nicht im Original*)

- Eine GLB-Datei enthält alle geöffneten Figuren, dazu jede Animation, die zu einer davon passt. Welche Spurgruppe gilt, entscheidet dieselbe Regel wie beim Abspielen.
- Die Bewegung wird mit 30 Bildern je Sekunde abgetastet, bei Zeitschritten unter 0,03 s mit 60.
- Ein Modell mit nur einem Knochen wird ein einfacher Gegenstand ohne Skelett.
- Fehlende Texturen werden gesucht: im Ordner der GR2-Datei, in „textures“, „texture“, „tex“ und „images“ darunter und entlang des in der Datei vermerkten Pfads. Gibt es mehrere Formate, gilt die Reihenfolge DDS, PNG, TGA, JPG, BMP.
- Der Alphakanal der Bilder fehlt in der GLB-Datei, weil er in Spielen oft Glanzwerte enthält und Blender damit die Farben abdunkelt.
- Beim Speichern als GR2 bleiben solche Bilder draußen; die Datei nennt wie vorher nur ihren Namen.
