# Mockup

The design of the interface, made as a Claude Design canvas. It contains sample data only.

These files are the source of the canvas. They need Claude Design to be displayed, and do not work
when opened directly in a browser.

| Board | File |
|---|---|
| 1. Missing files, tree | `Main.dc.html`, see below |
| 2. Missing files, list | `CompareFiles.dc.html` |
| 3. Duplicates | `Duplicates.dc.html` |
| 4. Before deleting | `Confirm.dc.html` |
| 5. Dark mode, right-click menu | `Dark.dc.html` |
| 6. Dark mode, Duplicates | `DarkDuplicates.dc.html` |
| 7. The rest of a scan, with the first answers | `Checking.dc.html` |
| 8. Ignored folders and files | `Ignored.dc.html` |
| 9. Dropping a subfolder | `Dropping.dc.html` |
| 10. Going through missing files | `Triage.dc.html` |
| 11. After Start over, and at first launch | `Empty.dc.html` |
| 12. Scanning, before the first answers | `Scanning.dc.html` |
| 13. A picture in large | `Large.dc.html` |
| 14. Copying missing files, before | `Copy.dc.html` |
| 15. During the copy | `CopyRun.dc.html` |
| 16. After the copy | `CopyDone.dc.html` |
| 17. Copying to a folder that is not in Reference | `CopyOutside.dc.html` |
| 18. A file without a picture | `NoPicture.dc.html` |

`Main.dc.html` holds the whole interface, and the other boards show it in another state. As it is long, it
is kept in two parts: `Main.layout.html` (layout and colors) and `Main.logic.js` (sample data, texts and
behavior). `python build.py` joins them. `canvas.json` places the boards on the canvas.

Not drawn: the warning for synced folders, the message for drives without a Recycle Bin, keyboard
shortcuts, and the settings page.
