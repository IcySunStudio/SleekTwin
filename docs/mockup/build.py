"""Joins the three parts of the main board into Main.dc.html, the file that Claude Design needs."""

from pathlib import Path

HERE = Path(__file__).parent
PROPS = (
    '{"theme":{"editor":"enum","options":["light","dark"],"default":"light"},'
    '"startMode":{"editor":"enum","options":["cmp","dup"],"default":"cmp"},'
    '"startView":{"editor":"enum","options":["folders","files"],"default":"folders"},'
    '"startAsk":{"editor":"boolean"},'
    '"startMenu":{"editor":"boolean"},'
    '"startCheck":{"editor":"boolean"},'
    '"startPanel":{"editor":"boolean"},'
    '"startDrop":{"editor":"boolean"},'
    '"startTriage":{"editor":"boolean"},'
    '"startEmpty":{"editor":"boolean"},'
    '"startCopy":{"editor":"enum","options":["","ask","out","run","done"],"default":""},'
    '"startDel":{"editor":"enum","options":["","run","done","stick","left","sync","anyway"],"default":""},'
    '"startPick":{"editor":"boolean"},'
    '"startSame":{"editor":"boolean"},'
    '"startAbout":{"editor":"boolean"},'
    '"startNew":{"editor":"boolean"},'
    '"startCrash":{"editor":"enum","options":["","next","report"],"default":""},'
    '"startFocus":{"editor":"text"},'
    '"$preview":{"width":1440,"height":860}}'
)

layout = (HERE / "Main.layout.html").read_text(encoding="utf-8")
sample = (HERE / "Main.sample.js").read_text(encoding="utf-8")
logic = (HERE / "Main.logic.js").read_text(encoding="utf-8")
script = f"<script type=\"text/x-dc\" data-dc-script data-props='{PROPS}'>\n{sample}{logic}</script>\n"
board = f"{layout}{script}</body>\n</html>\n"
(HERE / "Main.dc.html").write_text(board, encoding="utf-8", newline="\n")
