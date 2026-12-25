# OpenLaser – Kurzanleitung

Die wichtigsten Abläufe an der Gweike-Anlage, in der Reihenfolge, in der man sie
braucht. Die ausführliche (englische) Anleitung ist [USAGE.md](USAGE.md).

> Sicherheit zuerst: OpenLaser nie gleichzeitig mit Mlaser betreiben. Vor jeder
> Bewegung prüfen, dass der Verfahrweg frei ist. Erste Schnitte immer mit
> **Probelauf** und **Umfahren** kontrollieren.

## 1. Starten

- **OpenLaser (Maschine)** auf dem Desktop startet mit der echten Steuerung,
  **OpenLaser Simulator** ohne Maschine – zum Üben und Ausprobieren.
- Oben die drei Schritte: **Teile → Vorbereitung → Maschine**. Daneben die
  Materialbibliothek, die Einstellungen und die Alarme.
- OpenLaser startet in der **Vorbereitung**. Der offene Auftrag ist auch nach
  einem Neustart wieder da. Ist nichts offen, geht es dort mit **Neue Skizze**,
  **Teil öffnen** oder **Text hinzufügen** los.
- Sprache: Einstellungen → Allgemein → *Sprache · Language*.
- Wird ein Fenster „… hat die Steuerung“ angezeigt, bedient gerade ein anderer
  Bildschirm (z. B. das Handy). **Bedienung übernehmen** holt sie hierher.

## 2. Teile

- **+ DXF / SVG** importiert Zeichnungen. Unter **…** daneben: **Ordner
  importieren** für ganze Ordner, **Bild importieren** für Fotos/Grafiken (PNG,
  JPEG, BMP, WebP, GIF) zum Graustufen-Gravieren und **Neues Projekt**.
- Nach dem Import zeigt eine Prüfung Größe, offene Konturen und Probleme.
- Ist eine Zeichnung zackig nachgezeichnet, hat sie Lücken, doppelte oder sich
  kreuzende Linien, bietet OpenLaser nach dem Import **Reparieren** an. Später
  geht es beim Teil unter **Mehr** mit **Zeichnung reparieren…**. Rechts zeigt
  eine Lupe vorher (rot) und nachher (blau); mit dem Zeiger über die Zeichnung
  fahren, um andere Stellen anzusehen. Danach **Überschreiben** oder **Als Kopie
  speichern**. Was rot bleibt, kreuzt sich wirklich und muss von Hand geändert
  werden.
- Mehrere Teile in einen Auftrag: **Teile auswählen**, Teile antippen, dann
  **Auftrag vorbereiten**.
- Reiter **Skizzen** zeigt alle Skizzen; Doppelklick auf eine Karte oder
  **Skizze bearbeiten** öffnet sie wieder.
- Ein gespeicherter Auftrag öffnet immer so, wie er gespeichert wurde. Nicht
  gespeicherte Änderungen holt **Rückgängig** zurück.

## 3. Skizze (eigene Teile zeichnen)

- In der Vorbereitung rechts oben zwischen **Skizze** und **Vorbereiten**
  umschalten. Was gezeichnet wurde, übernimmt der Auftrag beim Zurückschalten;
  Material und Einstellungen bleiben.
- Es gibt zwei Zeichenwerkzeuge. Das **parametrische** ist da, wenn neben der
  `machine.toml` oder neben `OpenLaser.exe` der Ordner `solidcraft` liegt,
  sonst (und immer am Handy) zeichnet das **einfache**. Umschalten: **⋯**
  neben dem Skizzennamen → **Einfachen / Parametrischen Skizzierer nehmen**.
- **Rückgängig** und **Wiederholen** sind die zwei großen Pfeiltasten ganz links
  in der Werkzeugleiste, in beiden Zeichenwerkzeugen (auch **Strg+Z** und
  **Strg+Y**). Sie gehen auch mitten im Zeichnen, Linie für Linie.
- Eine entfernte Skizze holt man über **⋯** → **Entfernen rückgängig** zurück.

**Parametrisch**

- Werkzeuge stehen oben, der kleine Pfeil daneben zeigt weitere Arten
  (z. B. Rechteck aus der Mitte). **Esc** beendet ein Werkzeug.
- Der gelbe Punkt ist der Nullpunkt. Was daran hängt und bemaßt ist, kann nicht
  mehr verrutschen; unten links steht, wie viele Maße noch offen sind.
- Ein Maß darf eine Formel sein (`Breite / 2`). Namen vergibt man unter
  **Parameter**. Muster, Lochkreis und Versatz laufen bei Änderungen mit.
- Skizzen aus dem einfachen Werkzeug bringen ihre Maße mit. Umgekehrt nicht:
  Wer eine parametrische Skizze im einfachen Werkzeug ändert, verliert ihre
  Maße und Formeln. Ein Hinweis steht darüber, ansehen und schneiden geht immer.
- Eingesetzter Text ist danach Kontur, kein Text mehr.
- Solange die Maschine fährt, wartet das Werkzeug und öffnet danach von selbst.
  Das Laden würde die Bedienung sonst kurz anhalten.

**Einfach**

- Werkzeuge: Linie, Rechteck, Kreis, Bogen, Polygon, Langloch, Text …
  Maße während des Zeichnens eintippen, **Tab** wechselt das Feld, **Enter**
  übernimmt.
- Bemaßen: Bemaßungswerkzeug, dann Punkte, Linien oder Kreise anklicken.
  Kreismittelpunkte leuchten auf, wenn man darüberfährt.
- Blau = noch beweglich, Schwarz = vollständig bestimmt.
- Text bleibt Text: verschieben, Doppelklick zum Ändern (Schrift, Größe),
  am **Eckgriff** ziehen zum Skalieren. Schriften des PCs sind wählbar.

**Für beide**

- **Reparieren** (Gruppe Prüfen; im einfachen Werkzeug bei schmalem Fenster das
  letzte Symbol unter Ändern) macht aus vielen kurzen, zackigen Strichen saubere
  Linien und Bögen, schließt kleine Lücken und entfernt doppelte Linien.
  **Rückgängig** nimmt alles auf einmal zurück. Maße an neu gezeichneten Linien
  gehen dabei verloren, also zuerst reparieren, dann bemaßen.
- Ist das Teil im offenen Auftrag vergrößert oder verkleinert, steht das in der
  Skizze dabei: „Im Auftrag auf 600 %: 10 mm hier sind dort 60 mm.“
- **Als Skizze bearbeiten** (in den Teile-Details) öffnet ein vorhandenes Teil
  als Skizze; Brücken aus dem Auftrag werden mit übernommen.
- Was du unter **Vorbereiten** löschst, verschwindet beim Wechsel auch aus der
  Skizze; **Zurück** holt es wieder. Liegt die Kontur bei einer anderen Kopie
  noch auf dem Blech, oder hat der Auftrag mehrere Tafeln, bleibt sie in der
  Skizze.
- Eine Skizze sichert sich laufend selbst. Schneiden legt **kein** Teil an und
  ändert kein gespeichertes Teil. Das macht nur **Als Teil speichern**: Gibt es
  das Teil schon, wählst du **Überschreiben** oder **Als Kopie speichern**.

## 4. Vorbereitung

1. **Material wählen** – Rezept nach Material, Dicke und Gas. In der
   Materialbibliothek filtern die Chips nach Herkunft: *Gweike*, *Eigene*,
   *Beispiele*. Was zuletzt gewählt wurde, steht oben unter *Zuletzt verwendet*
   und ist beim nächsten Teil schon vorgewählt.
2. Bearbeitung oben einstellen: **Anschnitt / Auslauf**, **Mikrostege**,
   **Kühlpunkte**, **Schnittfuge**, **Brücken**; links **Schnittreihenfolge**,
   **Startpunkt**, **Gemeinsame Kanten**, **Flycutting**, **Gravieren**,
   **Nesting**, **Großformat**, **Biegekante**. Die Reihenfolge der Werkzeuge
   änderst du unter Einstellungen → Allgemein → **Anordnen**. Gezoomt wird mit
   dem Mausrad oder zwei Fingern.
3. **Einzelne Kontur:** antippen, dann steht rechts alles zu ihr. Ein Tipp ins
   Leere bringt das normale Menü zurück.
   - **Innenkontur / Außenkontur** legt Anschnitt, Auslauf und Schnittfuge
     zusammen auf die andere Seite. Von selbst gilt: Nur der äußerste Umriss
     eines Teils ist außen, alles darin ist innen. Liegt in einem Ausschnitt ein
     eigenes Teil, das gut bleiben soll, stell es auf **Außenkontur**.
   - Darunter Anschnitt, Auslauf, Schnittfuge, Mikrostege, Kühlpunkte und Start
     nur für diese Kontur. Eigene Werte haben einen violetten Punkt, die Kontur
     ist **violett gestrichelt** umrandet.
   - Liegen gleiche Teile auf dem Blech, gilt die Änderung für alle, auch nach
     dem Nesten. Mit dem Schalter gilt sie **nur hier**.
   - **Mehrere antippen** sammelt Konturen, **Ganzes Teil** wählt das Teil zum
     Verschieben und Drehen.
   - **Nur diese Kontur schneiden** schneidet sie allein, zum Beispiel wenn ein
     Schnitt nicht durchging. Der Nullpunkt bleibt, wo er ist, die Kontur also
     an ihrem Platz. **Alles schneiden** hebt das wieder auf.
4. In einem offenen Werkzeug oben wählen, für wen es gilt: die Auswahl, eine
   **Ebene** oder der ganze Auftrag. Ein Werkzeug auf **Aus** schaltet es
   überall aus. Innen wird immer vor außen geschnitten. Nur eine von Hand
   gewählte Reihenfolge bleibt, wie sie ist; OpenLaser warnt dann.
5. Brücken: erste Kante anklicken, zur zweiten fangen, klicken. Jede Brücke ist
   einzeln löschbar.
6. **Gravieren**: Flächen oder Konturen wählen, *Gemeinsam* (ein Scan über alle)
   oder *Einzeln* (Objekt für Objekt). Wer nach der Füllung die Umrisse abfährt,
   kann mit **Innenkonturen auch abfahren** die Löcher auslassen. Das zuletzt gewählte Gravurrezept wird vorgeschlagen.
7. **Nesting** legt die Teile gerade und mit dem eingestellten Abstand in die
   Ecke, der Rest des Blechs bleibt am Stück. Anschnitte halten nur dort Platz,
   wo sie liegen. Reinigt das Rezept den Einstich, bleibt auch dieser Kreis
   frei. *Quer zur Faser* zählt immer ab der Zeichnung.
8. **Großformat** ist für Zeichnungen, die länger sind als der Tisch. **In
   Abschnitte teilen** legt die Grenzen selbst, dorthin, wo wenig durchgetrennt
   wird. Liegt die lange Seite quer, heißt der Knopf **Drehen und teilen**. In
   der Breite muss die Zeichnung auf den Tisch passen. Es bleibt ein Auftrag;
   geschnitten wird ein Abschnitt nach dem anderen (Kapitel 5).
   - **Verschieben:** Im Bild eine Grenzlinie nach oben oder unten ziehen, oder
     einen ganzen Abschnitt an seiner Nummer. Genau geht es rechts mit **−** und
     **+** oder durch Eintippen. Länger, als die Maschine reicht, wird kein
     Abschnitt.
   - Was in einen Abschnitt passt, wird dort ganz geschnitten. Nur längere
     Konturen werden an der Grenze geteilt; die Stücke laufen ein wenig
     übereinander.
   - **Kreuze:** An jeder Grenze werden zwei Kreuze in den Abfall graviert, links
     und rechts, beide genau auf einer Linie quer über den Tisch. Mit **Links**
     und **Rechts** setzt du sie um.
   - **Kreuze gravieren:** Rezept wählen oder Höhe, Duty Cycle, Leistung,
     Frequenz und Geschwindigkeit selbst einstellen. Das gilt nur für diesen
     Auftrag. Beim Faserlaser gibt eine kleine Höhe eine feine Linie.
9. **Ebenen:** Eine DXF bringt ihre eigenen Ebenen mit. Beim Öffnen legt
   OpenLaser alles, was einfach geschnitten wird, auf eine Ebene
   **Schnittkonturen**. **Wieder trennen** holt die Ebenen der Datei zurück.
   Ebenen, die nach Biegelinie oder Gravur heißen (BEND, BIEGUNG, GRAVUR …),
   werden graviert statt geschnitten. Sie brauchen ein eigenes Gravurrezept:
   Ebene antippen und wählen, oder die Ausgabe ausschalten.
10. **Auftrag speichern**, wenn man ihn wieder braucht.

Einzelteile und Kleinserien brauchen kein Speichern: zeichnen, **Vorbereiten**,
Material wählen, schneiden, Nullpunkt versetzen, nächstes Stück. Alles auswählen
(Strg+A) und **Löschen** leert das Blech; gespeicherte Teile, Aufträge und
Skizzen bleiben.

## 5. Maschine

1. **Verbinden**, dann **Referenzfahrt**.
2. Blech einlegen und den Nullpunkt wählen:
   - **Fliegend**: Der Schnitt beginnt dort, wo der Kopf steht. Für das nächste
     Stück einfach den Kopf weiterfahren.
   - **Absolut**: Der Nullpunkt bleibt an einer festen Stelle auf dem Tisch, zum
     Beispiel an einem Anschlag. Beim Umschalten gilt die Stelle unter dem Kopf.
     X oder Y antippen und eintippen oder den Kopf hinfahren und
     **Hier neu setzen** halten. Zurück von Fliegend gilt wieder die vorige Stelle.
3. **Umfahren** zeigt die Lage auf dem Blech (Kopf bewegt sich!).
   **Blech ausmessen…** bei den Pfeiltasten misst Lage und Größe des Blechs.
4. Neu oder unsicher: erst **Probelauf** (ohne Laser), oben neben *Schneiden*.
   Oder **Simulation**: gleiches Bild wie beim Schneiden, nur blau und ohne
   Maschinentasten. Der Kreis ist klein auf Schneidhöhe und groß, wenn der Kopf
   abhebt. Ein Tipp auf einen Schnitt springt dorthin, rechts stehen Laufzeit
   und Kosten. **Simulation beenden** führt zurück. Bewegt sich die Maschine, sind ihre Tasten sofort wieder da.
5. **Starten** → **Preflight-Checkliste** abhaken → Schnitt läuft.
   **Folgen** hält die Ansicht beim Kopf.
6. **Pause** hält an (Position bleibt), **Fortsetzen** fährt dort weiter.
   **Stopp** beendet den Lauf. **Wiederanlauf anpassen** startet ab einer
   gewählten Stelle neu.
   Unter **Wiederanlauf anpassen** → **Wiederanlaufpunkt anpassen** geht es mit
   **← Zurück** und **Vorwärts →** auf der Schnittbahn vor und zurück.
7. Danach **Postflight-Checkliste**; Restblech bei Bedarf als Rest speichern.

Düsenhöhe: Schneiden mit kapazitiver Höhenregelung. Gravieren mit fester Höhe:
Der Kopf tastet am Konturanfang an, hebt um die Schnitthöhe ab und hält sie.

**Großformat: ein Blech in Abschnitten schneiden**

1. Das untere Ende der Zeichnung auf den Tisch legen, der Rest des Blechs steht
   hinten über. Nullpunkt setzen und starten wie immer. Zuerst werden die zwei
   Kreuze für den nächsten Abschnitt graviert, dann wird geschnitten.
2. Blech nach vorn schieben. Die Karte **Großformat** sagt, wie weit ungefähr.
3. **Zum linken Kreuz** halten: Der Kopf fährt hin und bleibt oben, das Rotlicht
   geht an. Blech verschieben, bis das Kreuz ungefähr darunter liegt. Dann
   **Ungefähr ausgerichtet, Kopf absenken** halten: Der Kopf geht auf 3, 4 oder
   5 mm über das Blech, folgt ihm, und der Punkt wird fein. Hände dabei weg.
4. Blech oder Kopf fein nachstellen, bis der Punkt genau auf dem Kreuz steht, und
   **Linkes Kreuz übernehmen, weiter zum rechten** halten. Der Kopf fährt hoch,
   rüber und wieder runter, dort auf dieselbe Z-Höhe wie am ersten Kreuz, ohne
   nach dem Blech zu tasten. Findet er beim Absenken kein Blech, fährt er von
   selbst hoch, und der Auftrag bleibt, wie er ist; vor dem Schneiden dann Z neu
   kalibrieren. Dort genauso stellen und übernehmen. Mit den Knöpfen
   **Zum linken Kreuz** und **Zum rechten Kreuz** geht es hin und her, so oft du
   willst, auch bevor etwas übernommen ist; rechts anfangen geht auch. Beim
   CO₂-Laser schaltet OpenLaser das Rotlicht nicht, nimm dort das am Kopf. Jetzt
   sind Lage und Drehung des Blechs bekannt,
   der Schnitt dreht sich mit. Die Karte zeigt, ob der Abstand der Kreuze stimmt;
   ist er mehr als 1 mm daneben, wird das Kreuz nicht angenommen.
5. Mit denselben zwei Knöpfen kannst du zur Kontrolle noch einmal hinfahren.
   Dann starten. So geht es weiter bis zum letzten Abschnitt.

- **Pause** und **Fortsetzen** gehen wie sonst. Nach **Stopp** beginnt der
  Abschnitt beim nächsten Start von vorn.
- Unter **⋯**: **Letzten Abschnitt nochmal schneiden**, solange das Blech noch
  liegt, **Dieser Abschnitt ist schon geschnitten** und **Neues Blech**.
- Was geschnitten ist und wo das Blech liegt, weiß OpenLaser auch nach einem
  Neustart noch. Hat sich das Blech bewegt: **Beide Kreuze neu suchen**.
- Wie gut die Schnitte an den Grenzen zusammenpassen, hängt davon ab, wie genau
  der Punkt auf den Kreuzen steht. Erst an Abfall probieren.

## 6. Material und Gas

- Die 51 Gweike-Parameter sind als „… (Gweike)“ importiert (Notiz: Autor
  Gweike). Bei Gweikes „air“-Dateien ist das **N₂-Ventil** gewählt – wie bei
  den Faser-Schichten aus Mlaser. Geschnitten wird mit dem, was am N₂-Eingang
  hängt. Vor dem Schnitt die Versorgung prüfen.
- **Stickstoff** und **Druckluft** sind im Rezept zwei eigene Gase, geschaltet
  wird dasselbe Ventil. Die Checkliste sagt, was angesteckt sein muss, und die
  Kosten rechnen mit dem Preis des Gases im Rezept (Einstellungen → Kosten, Gas
  und Sicherung).
- Werte im Rezept antippen zum Ändern, **Rezept speichern** übernimmt. Schneidet
  der offene Auftrag mit diesem Rezept, kommt die Änderung dort von selbst an.

## 7. Sicherung und Update

- **Datensicherung**: Einstellungen → Kosten, Gas und Sicherung → *Sicherung
  herunterladen* (eine ZIP mit Teilen, Aufträgen, Rezepten, Skizzen,
  Einstellungen und Maschinensicherung). Zusätzlich legt OpenLaser bei jedem
  Start einmal am Tag eine Kopie unter `data\backups` ab (die letzten 14).
- **Wiederherstellen**: OpenLaser schließen, ZIP entpacken, den Ordner `data`
  über `OpenLaser-App\data` kopieren.
- **Update**: `scripts\OpenLaser-aktualisieren.cmd` im Quellordner doppelklicken.
  Es baut die neue Version, bittet das laufende OpenLaser sich zu schließen,
  legt die alte Version unter `OpenLaser-App\alt\` ab und startet die neue.

## 8. Wenn etwas hakt

- Meldungen oben im Bild: rote bleiben stehen bis **OK**, bei „Details“ steht
  die technische Ursache.
- Nach einem Verbindungsabbruch nie annehmen, dass Position oder Pause noch
  stimmen – erst Zustand an der Maschine prüfen.
- Im Zweifel erst im **Simulator** nachstellen.
