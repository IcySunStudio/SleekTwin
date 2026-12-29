const CL = 'E:\\Backup\\', RF = 'K:\\Photos\\';
const LIGHT = { chrome: '#E9ECF0', card: '#FFFFFF', soft: '#F4F6F8', pop: '#FFFFFF', ink: '#1B1F24', mut: '#59626E', mut2: '#4A5260', line: '#DFE4E9', line2: '#EEF1F4', ctl: '#C9D0D8', seg: '#E9ECF0', segOn: '#FFFFFF', focus: '#EDF2F9', ring: '#2F7BDE', or: '#D97706', orInk: '#9A4A05', bl: '#2F7BDE', blInk: '#1D5FBF', dropBg: '#FBEBD8', okBg: '#DDF3E6', okInk: '#135C36', missBg: '#FBE3E1', missInk: '#98201A', unkBg: '#E4E8ED', unkInk: '#3D4550', keptBg: '#E1ECFB', keptInk: '#184F9E', prim: '#1B1F24', primInk: '#FFFFFF', dang: '#A3201A', dangLine: '#E0A29D', bar: '#1B7F4B', barBg: '#F2C4C0' };
const DARK = { chrome: '#14171A', card: '#1D2125', soft: '#262B30', pop: '#2A2F35', ink: '#E8EBEE', mut: '#A2ABB5', mut2: '#B4BCC5', line: '#31373D', line2: '#282D33', ctl: '#474F58', seg: '#14171A', segOn: '#363D45', focus: '#28323F', ring: '#6AA5F0', or: '#EF9F4A', orInk: '#F2AE66', bl: '#6AA5F0', blInk: '#8DBCF6', dropBg: '#46331F', okBg: '#1B3A2A', okInk: '#8EDDB0', missBg: '#47211F', missInk: '#F6ACA6', unkBg: '#343B43', unkInk: '#C8CFD7', keptBg: '#1F3450', keptInk: '#A6CBFA', prim: '#E8EBEE', primInk: '#14171A', dang: '#C2352D', dangLine: '#7D3E39', bar: '#4FBF84', barBg: '#5B302C' };
// Shared by many elements of the page.
const SHARED = { btn: 'font: inherit; border: 1px solid var(--ctl); background: var(--card); color: var(--ink)', cut: 'overflow: hidden; text-overflow: ellipsis; white-space: nowrap', plain: 'font: inherit; padding: 0; border: 0; background: none', folderIcon: 'M1.5 4.5A1.5 1.5 0 0 1 3 3h3.6l1.9 2H15a1.5 1.5 0 0 1 1.5 1.5v7A1.5 1.5 0 0 1 15 15H3a1.5 1.5 0 0 1-1.5-1.5z', item: 'font: inherit; text-align: left; padding: 7px 10px; border: 0; border-radius: 6px; background: transparent; color: var(--ink)', pill: 'display: inline-block; white-space: nowrap; padding: 3px 8px; border-radius: 6px; font-size: 12px; font-weight: 500', disc: 'width: 26px; height: 26px; flex-shrink: 0; border-radius: 13px; color: #FFFFFF; font-weight: 600; display: flex; align-items: center; justify-content: center', shade: 'position: absolute; inset: 0; display: flex; align-items: center; justify-content: center; background: rgba(0,0,0,0.5)', tile: 'width: 32px; height: 32px; padding: 0; border: 0; border-radius: 8px; background: transparent; color: var(--mut2); display: flex; align-items: center; justify-content: center', small: 'width: 22px; height: 22px; flex-shrink: 0; padding: 0; border: 0; border-radius: 6px; background: transparent; font: inherit; color: var(--mut); display: flex; align-items: center; justify-content: center', head: 'text-align: left; border-bottom: 1px solid var(--line)', sort: 'font: inherit; padding: 0; border: 0; background: none; font-weight: 600; font-size: 12px', main: 'font: inherit; font-weight: 600; border: 0; border-radius: 8px; background: var(--prim); color: var(--primInk)', tick: 'width: 16px; height: 16px; margin: 0; accent-color: var(--prim)', row: 'display: flex; align-items: center', col: 'display: flex; flex-direction: column', hush: 'font-size: 12px; color: var(--mut)', hint: 'font-size: 12px; color: var(--mut2)', body: 'flex: 1; min-width: 0', num: 'white-space: nowrap; font-variant-numeric: tabular-nums', low: 'box-shadow: 0 10px 28px rgba(0,0,0,0.28); position: absolute' };
const css = (t, dark) => 'color-scheme: ' + (dark ? 'dark' : 'light') + '; ' + Object.keys(t).map((k) => '--' + k + ': ' + t[k]).join('; ');
const LEAF0 = {
 cam: { name: 'Camera', pre: '', path: CL + 'Phone 2026-12\\Camera', hid: 9, n: 1204, found: 1191, miss: 12, safe: 3790, size: '4.1 GB', ref: 'Photos', refPre: 'K:\\', refNote: '22 subfolders', diff: 8 },
 wa: { name: 'WhatsApp Images', pre: '', path: CL + 'Phone 2026-12\\WhatsApp Images', hid: 3, n: 846, found: 846, miss: 0, ign: 409, safe: 620, size: '620 MB', ref: 'Photos', refPre: 'K:\\', refNote: '14 subfolders', diff: 231 },
 ski: { name: 'Ski trip', pre: '', path: CL + 'Phone 2026-12\\Ski trip', hid: 2, n: 310, found: 310, miss: 0, safe: 1100, size: '1.1 GB', ref: 'Ski', refPre: '…\\2026\\', refNote: 'same structure', diff: 0 },
 aug: { name: 'Phone 2026-08', pre: CL, path: CL + 'Phone 2026-08', hid: 14, n: 1020, found: 1020, miss: 0, safe: 3400, size: '3.4 GB', ref: 'Photos', refPre: 'K:\\', refNote: '31 subfolders', diff: 64 }
};
const DEC0 = { name: 'Phone 2026-12', path: CL + 'Phone 2026-12', n: 2360, found: 2347, size: '5.8 GB', ref: 'Photos', refNote: '37 subfolders', diff: 239 };
const FILES0 = [
 ['f1', 'cam', 'IMG_0412.jpg', 3.1, '12-03', 'miss'],
 ['f2', 'cam', '.trashed-1799020800-IMG_0390.jpg', 2.9, '12-05', 'miss'],
 ['f3', 'cam', 'Trip.gpx', 0.2, '12-06', 'unk'],
 ['f4', 'cam', 'IMG_0413.jpg', 2.8, '12-03', 'ok', 'Beach', 'sunset.jpg'],
 ['f5', 'cam', 'IMG_0420.jpg', 3.6, '12-04', 'ok', 'Beach', 'IMG_0420.jpg'],
 ['f6', 'ski', 'IMG_0398.jpg', 3.4, '11-28', 'ok', 'Ski', 'IMG_0398.jpg'],
 ['f7', 'ski', 'IMG_0401.jpg', 3.9, '11-28', 'ok', 'Ski', 'IMG_0401.jpg'],
 ['f8', 'wa', 'IMG-20261121-WA0007.jpg', 0.4, '11-21', 'ok', 'Family', 'birthday.jpg'],
 ['f9', 'aug', 'VID_0061.mp4', 188, '07-14', 'ok', 'Summer', 'VID_0061.mp4'],
 ['f10', 'aug', 'IMG_0102.jpg', 2.6, '07-12', 'ok', 'Summer', 'IMG_0102.jpg'],
 ['m0', 'cam', 'IMG_0431.jpg', 3.3, '12-06', 'miss'],
 ['m1', 'cam', 'VID_0112.mp4', 42, '12-06', 'miss'],
 ['m2', 'cam', 'IMG_0433.jpg', 2.7, '12-07', 'miss'],
 ['m3', 'cam', 'IMG_0440.jpg', 3.8, '12-07', 'miss']
].map(([id, p, name, mb, day, st, dir, ref]) => ({ id, p, name, mb, date: '2026-' + day, st, hid: name[0] === '.', dir: '2026\\' + dir + '\\', ref }));
const MISSING = { n: 12, mb: 74 }, SORT = 'To sort';
// The other copies in Reference, after the most similar one.
const ALSO = { f5: ['Best of\\IMG_0420.jpg', '2025\\To sort\\beach (3).jpg'], f8: ['Best of\\birthday.jpg', '2026\\From Alice\\cake.jpg', '2026\\Prints\\12.jpg', 'Wallpapers\\birthday.jpg', 'Wallpapers\\old\\birthday.jpg'] };
// Places that share files. A few of the files of each: name, MB, date, folder in Reference. Subfolders at the same place in all copies stay inside.
const GROUPS = [
 { title: '640 identical files', mb: 2100, n: 640, items: [{ r: 1, pre: 'K:\\', name: 'Photos', spread: 22, part: '640 files', at: [['2026\\Summer', 212], ['2026\\Lake', 164], ['2025\\Autumn', 51]] }, { pre: CL + 'Phone 2026-08\\', name: 'Camera', part: '640 of 910 files' }, { pre: CL + 'Phone 2026-12\\', name: 'Camera', part: '640 of 1,204 files' }],
  subs: [{ title: '2026-07', n: 352, mb: 1250, files: [['VID_0060.mp4', 74, '2026-07-13', 'Summer']], subs: [{ title: 'Bursts', n: 180, mb: 520, files: [['IMG_0310_2.jpg', 3.4, '2026-07-21', 'Lake']], subs: [{ title: 'Beach', n: 42, mb: 130, files: [['IMG_0310_1.jpg', 3.4, '2026-07-21', 'Lake']] }] }] }, { title: 'Screen recordings', n: 24, mb: 310, files: [['REC_0007.mp4', 64, '2026-07-30', 'Summer']] }],
  files: [['VID_0061.mp4', 188, '2026-07-14', 'Summer'], ['VID_0058.mp4', 96, '2026-07-12', 'Summer'], ['IMG_0102.jpg', 3.9, '2026-07-12', 'Summer'], ['IMG_0104.jpg', 3.6, '2026-07-12', 'Summer']] },
 { title: '551 identical files', mb: 1690, n: 551, items: [{ r: 1, pre: 'K:\\', name: 'Photos', spread: 18, part: '551 files', at: [['2026\\Autumn', 190], ['2026\\Beach', 122], ['2026\\Alice', 64]] }, { pre: CL + 'Phone 2026-12\\', name: 'Camera', part: '551 of 1,204 files' }], files: [['VID_0098.mp4', 141, '2026-11-02', 'Autumn'], ['IMG_0385.jpg', 4.1, '2026-11-02', 'Autumn']] },
 { title: '284 identical files', mb: 1240, n: 284, items: [{ r: 1, pre: 'K:\\', name: 'Photos', spread: 9, part: '284 files', at: [['2026\\Alice', 118], ['2026\\Garden', 73], ['2025\\Autumn', 31]] }, { pre: CL, name: 'Phone 2026-08', part: '284 of 1,020 files' }], files: [['VID_0019.mp4', 220, '2026-06-08', 'Alice'], ['IMG_0033.jpg', 3.7, '2026-06-08', 'Alice']] },
 { title: 'Ski trip', info: 'identical folders, 310 files', mb: 1100, n: 310, items: [{ r: 1, pre: RF + '2026\\', name: 'Ski', part: 'all its files' }, { pre: CL + 'Phone 2026-12\\', name: 'Ski trip', part: 'all its files' }], files: [['VID_0044.mp4', 160, '2026-12-02', ''], ['IMG_0398.jpg', 3.5, '2026-12-01', '']] },
 { title: 'WhatsApp Sent', info: 'identical folders, 96 files', mb: 58, n: 96, items: [{ r: 1, pre: RF + 'Messages\\', name: 'Sent 2026', part: 'all its files' }, { pre: CL + 'Phone 2026-08\\', name: 'WhatsApp Sent', part: 'all its files' }, { pre: CL + 'Phone 2026-12\\WhatsApp Images\\', name: 'Sent', part: 'all its files' }], files: [['IMG-20260702-WA0001.jpg', 0.9, '2026-07-02', '']] },
 { title: '2 files', info: 'with copies in the same folder', twice: 1, mb: 45.1, n: 2, items: [{ pre: CL + 'Phone 2026-12\\', name: 'Camera', part: '4 of 1,204 files' }], files: [['VID_0112.mp4', 42, '2026-12-06', '', 'ski (1).mp4'], ['IMG_0412.jpg', 3.1, '2026-12-03', '', 'beach.jpg']] },
 { title: '38 identical files', mb: 160, n: 38, items: [{ r: 1, pre: RF + '2025\\', name: 'Italy', part: '38 of 214 files' }, { r: 1, pre: RF, name: 'Best of Italy', part: 'all its files' }], files: [['VID_0009.mp4', 52, '2025-05-03', ''], ['IMG_0071.jpg', 4.2, '2025-05-04', '']] }
].map((g, i) => {
 const id = 'g' + i, make = (list, places, pid) => (list ?? []).map(([title, mb, part, dir, also], j) => ({ id: pid + '.' + j, title, mb, part, also, n: 1, info: also ? 'names differ' : 'same name', files: [], subs: [], items: also ? [title, also].map((name) => ({ pre: places[0].pre + places[0].name + '\\', name, part })) : places.map((x) => ({ r: x.r, pre: x.at ? RF + '2026\\' + dir + '\\' : x.pre + x.name + '\\', name: title, part })) }));
 const dive = (list, places, pid) => (list ?? []).map((b, j) => { const sid = pid + '/' + j, at = places.map((x) => x.r ? x : { pre: x.pre + x.name + '\\', name: b.title, part: b.n + ' of ' + (b.n + 15) + ' files' }); return { ...b, id: sid, items: at, subs: dive(b.subs, at, sid), files: make(b.files, at, sid) }; });
 return { ...g, id, subs: dive(g.subs, g.items, id), files: make(g.files, g.items, id) };
});
const inner = (g) => [...g.subs.flatMap((b) => [b, ...inner(b)]), ...g.files], filesOf = (g) => inner(g).filter((f) => f.n === 1);
const GROUP = Object.fromEntries(GROUPS.flatMap((g) => [g, ...inner(g)]).map((g) => [g.id, g]));
const copiesOut = (g) => g.items.filter((i) => !i.r).length, sideOf = (g) => !copiesOut(g) ? 'ref' : g.items.some((i) => i.r) ? 'both' : 'clean';
const gain = (g) => g.twice ? g.mb : g.mb * (sideOf(g) === 'clean' ? copiesOut(g) - 1 : copiesOut(g));
const inRef = (g) => g.items.some((i) => i.r);
const num = (n) => String(n).replace(/\B(?=(\d{3})+$)/g, ',');
const size = (m) => m >= 1000 ? (m / 1000).toFixed(1) + ' GB' : (m >= 10 ? Math.round(m) : m.toFixed(1)) + ' MB';
const files = (n) => num(n) + (n === 1 ? ' file' : ' files');
const MUT = 'var(--mut)', WARN = 'var(--orInk)', RED = 'var(--missInk)', BLUE = 'var(--blInk)', CLEAR = 'transparent';
const TONE = { ok: ['var(--okBg)', 'var(--okInk)'], miss: ['var(--missBg)', RED], unk: ['var(--unkBg)', 'var(--unkInk)'], kept: ['var(--keptBg)', 'var(--keptInk)'], chk: ['var(--soft)', 'var(--mut2)'] };
const TOTAL = 3367, DONE = { ski: 310, wa: 846, cam: 1191, aug: 1020 };
const SYSTEM = 'System and program folders', HIDDEN = 'Hidden folders, such as .git', LEFTOVERS = 'Thumbs.db, desktop.ini, .DS_Store';
const MINE = [{ name: '*.tmp', n: 12 }, { name: 'Screenshots', n: 48 }];
// The folders chosen by the user, each with what is left out of it.
const CHOSEN = [
 { side: 0, name: 'Phone 2026-08', at: 'E:\\Backup', n: '1,020 files, 3.4 GB', sample: 'WhatsApp Sent', except: [] },
 { side: 0, name: 'Phone 2026-12', at: 'E:\\Backup', n: '2,360 files, 5.8 GB', sample: 'Camera\\Burst', except: ['WhatsApp Images\\.thumbnails'] },
 { side: 1, name: 'Photos', at: 'K:\\ (network drive)', n: '41,208 files, 212 GB', sample: 'To sort', except: [] }
];
const LEFT = { 'WhatsApp Images\\.thumbnails': 409 };
const kindOfRule = (v) => /^([a-z]:|[\\/])/i.test(v) ? 'abs' : /[\\/]/.test(v) ? 'rel' : /[*?]/.test(v) ? 'pat' : 'name';
const meaning = (v) => { const k = kindOfRule(v); return k === 'abs' ? 'Only this folder or file' : k === 'rel' ? 'Every path that ends with ' + v : k === 'name' ? 'Every file or folder named “' + v + '”' : /^\*[^*?]+$/.test(v) ? 'Every name that ends with ' + v.slice(1) : 'Every name like this one, where * stands for any text'; };
const matcher = (v) => { const c = (x) => x.replace(/\//g, '\\').toLowerCase(), k = kindOfRule(v), body = c(v).replace(/[.+^${}()|[\]\\]/g, '\\$&').replace(/\*/g, '[^\\\\]*').replace(/\?/g, '[^\\\\]'), re = new RegExp((k === 'abs' ? '^' : '(^|\\\\)') + body + '(\\\\|$)'); return (path) => re.test(c(path)); };
const kindOf = (name) => /mp4$/.test(name) ? 'Video' : /jpg$/.test(name) ? 'Image' : name.split('.').pop().toUpperCase() + ' file';
const iconOf = (n) => /mp4$/.test(n) ? 'M3 3h12v12H3zM6 3v12M12 3v12M3 9h12M3 6h3M3 12h3M12 6h3M12 12h3' : /jpg$/.test(n) ? 'M3 3h12v12H3zM3 13l3-3 2 2 4-4 3 3M7 6v1' : 'M4 2h6.2L14 5.8V16H4zM10 2v4h4';

class Component extends DCLogic {
 state = {};
 componentWillUnmount() { clearInterval(this.timer); clearInterval(this.timer2); }
 run() {
  clearInterval(this.timer);
  if (typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches) { this.setState({ lp: DONE, paused: false }); return; }
  this.timer = setInterval(() => this.step(34), 80);
 }
 step(budget) {
  const lp = { ...(this.state.lp ?? DONE) }, sel = this.state.sel ?? { ski: 1 }, ids = Object.keys(DONE);
  [...ids.filter((i) => sel[i]), ...ids.filter((i) => !sel[i])].forEach((i) => { const k = Math.min(budget, DONE[i] - lp[i]); lp[i] += k; budget -= k; });
  this.setState({ lp });
  if (ids.every((i) => lp[i] === DONE[i])) clearInterval(this.timer);
 }
 renderVals() {
 const s = this.state, P = this.props, set = (o) => this.setState(o);
 let rows;
 // Missing files that were copied to Reference: all of them, or some by their id.
 const cp = s.copy !== undefined ? s.copy : P.startCopy ? { step: P.startCopy === 'out' ? 'ask' : P.startCopy, out: P.startCopy === 'out', id: 'all', ...MISSING } : null, got = s.got ?? (P.startCopy === 'done' ? ['all'] : []), has = (id) => got.includes('all') || got.includes(id);
 const nGot = got.includes('all') ? MISSING.n : got.length;
 const LEAF = { ...LEAF0, cam: { ...LEAF0.cam, found: LEAF0.cam.found + nGot, miss: LEAF0.cam.miss - nGot } }, DEC = { ...DEC0, found: DEC0.found + nGot };
 const FILES = FILES0.map((f) => f.st === 'miss' && has(f.id) ? { ...f, st: 'ok', dir: SORT + '\\Phone 2026-12\\Camera\\', ref: f.name } : f);
 const mode = s.mode ?? P.startMode ?? 'cmp', view = s.view ?? P.startView ?? 'folders', isDark = (s.theme ?? P.theme ?? 'light') === 'dark';
 const isCmp = mode === 'cmp', isFiles = view === 'files';
 const sel = s.sel ?? (P.startTriage ? {} : isFiles ? { f4: 1, f6: 1 } : { ski: 1 });
 const ex = s.ex ?? {}, open = s.open ?? { dec: 1, cam: 1 }, flt = s.flt ?? (P.startTriage ? 'miss' : 'all'), q = s.q ?? '';
 const sort = s.sort ?? 'status', dir = s.dir ?? 1;
 const lp = s.lp ?? (P.startCheck ? { ski: 310, wa: 524, cam: 0, aug: 0 } : DONE), read = lp.ski + lp.wa + lp.cam + lp.aug, checking = read < TOTAL, scanning = checking && !s.paused, busy = scanning ? 'Checking…' : 'Not checked', ready = (id) => lp[id] === DONE[id];
 const fOn = (f) => f.st === 'ok' && sel[f.p] ? !ex[f.id] : !!sel[f.id];
 const togLeaf = (ids, on) => { const n = { ...sel }, e = { ...ex }; ids.forEach((id) => { if (on) n[id] = 1; else delete n[id]; FILES.forEach((f) => { if (f.p === id && f.st === 'ok') { delete n[f.id]; delete e[f.id]; } }); }); set({ sel: n, ex: e }); };
 const togFile = (f) => { const n = { ...sel }, e = { ...ex }; if (f.st === 'ok' && sel[f.p]) { if (e[f.id]) delete e[f.id]; else e[f.id] = 1; } else if (n[f.id]) delete n[f.id]; else n[f.id] = 1; set({ sel: n, ex: e }); };
 const fold = (id) => () => set({ open: { ...open, [id]: !open[id] } });
 const defFocus = isCmp ? (P.startFocus ? P.startFocus : P.startTriage ? 'f1' : isFiles ? 'f5' : P.startMenu ? 'wa' : 'ski') : isFiles ? 'g0.0' : 'g0';
 const focus = s.focus && (isCmp ? s.focus[0] !== 'g' : s.focus[0] === 'g') ? s.focus : defFocus;
 const bg = (id) => id === focus ? 'var(--focus)' : 'var(--card)';
 const menuAt = (id, side, name, path) => (e) => {
  e.preventDefault();
  const w = e.currentTarget.closest('[data-win]').getBoundingClientRect(), z = w.width / 1440 || 1, b = e.currentTarget.getBoundingClientRect();
  const px = e.clientX || b.left + 60, py = e.clientY || b.top + 20;
  set({ focus: id, menu: { id, side, name, path, x: Math.min((px - w.left) / z, 1050), y: Math.min((py - w.top) / z, 700) } });
 };
 const chosen = s.chosen ?? (P.startEmpty ? [] : P.startTriage ? CHOSEN.map((c) => c.name === 'Phone 2026-12' ? { ...c, except: [...c.except, 'Camera\\' + FILES[1].name] } : c) : CHOSEN), dropping = s.dropping ?? P.startDrop ?? false, DRAG = 'WhatsApp Images';
 const change = (list, stale, more) => set({ chosen: list, dropping: false, menu: null, stale: (s.stale || stale) && list.length > 0, toast: null, ...more });
 // Ignores a path inside a chosen folder. What was already ignored inside it is not needed any more.
 const adding = (name, sub) => chosen.map((c) => c.name === name && !c.except.includes(sub) ? { ...c, except: [...c.except.filter((x) => !x.startsWith(sub + '\\')), sub] } : c);
 const back = (c, subs) => { const fresh = subs.some((x) => x in LEFT); change(chosen.map((x) => x === c ? { ...c, except: c.except.filter((y) => !subs.includes(y)) } : x), !!c.side, fresh ? { lp: { ...lp, wa: 0 } } : {}); if (fresh) this.run(); };
 const split = (path) => { const [name, ...sub] = path.slice(CL.length).split('\\'); return [name, sub.join('\\')]; };
 const ignoreNow = (path, id) => { const list = rows.map((r) => r.id), next = list[list.indexOf(id) + 1] ?? list[list.indexOf(id) - 1]; change(adding(...split(path)), false, { toast: { name: path.split('\\').pop(), chosen: s.chosen }, focus: next }); };
 const isIgn = (path) => chosen.some((c) => !c.side && c.except.some((x) => (path + '\\').startsWith(CL + c.name + '\\' + x + '\\')));
 const pathOf = (f) => LEAF[f.p].path + '\\' + f.name, gone = (id) => isIgn(LEAF[id].path);
 const stat = (id) => { const l = LEAF[id], out = gone(id) ? [] : FILES.filter((f) => f.p === id && isIgn(pathOf(f))), count = (st) => out.filter((f) => f.st === st).length, inner = chosen.flatMap((c) => c.except.filter((x) => (CL + c.name + '\\' + x).startsWith(l.path + '\\')).map((x) => LEFT[x] ?? 0)).reduce((a, b) => a + b, 0);
  return { n: l.n - out.length, found: l.found - count('ok'), miss: l.miss - count('miss'), ign: out.length + inner }; };
 const total = (ids) => ids.filter((id) => !gone(id)).map(stat).reduce((a, b) => ({ n: a.n + b.n, found: a.found + b.found, miss: a.miss + b.miss, ign: a.ign + b.ign }), { n: 0, found: 0, miss: 0, ign: 0 });
 const missingAt = (id) => { const f = FILES.find((x) => x.id === id); return f ? (f.st === 'miss' ? 1 : 0) : id === 'dec' ? total(['cam', 'wa', 'ski']).miss : LEAF[id] ? stat(id).miss : 0; };
 const ask = (id) => { const left = total(Object.keys(LEAF)).miss; const f = FILES.find((x) => x.id === id); set({ menu: null, copy: { step: 'ask', id, n: f ? 1 : left, mb: f ? f.mb : MISSING.mb * left / MISSING.n } }); };
 const verdict = (st, ok, busy) => st.miss ? ['! Keep: ' + st.miss + ' missing', ...TONE.miss] : st.n > st.found ? ['? Can’t tell', ...TONE.unk] : !ok ? [busy, ...TONE.chk] : st.ign ? ['✓ Safe, ' + num(st.ign) + ' ignored', 'var(--dropBg)', WARN] : ['✓ Safe to delete', ...TONE.ok];
 const isFile = (x) => /\.(jpg|mp4|gpx)$/.test(x), sizeOf = (x) => { const l = Object.values(LEAF).find((y) => y.path.endsWith('\\' + x)); return isFile(x) ? 1 : l ? l.n + Object.keys(LEFT).filter((y) => y.startsWith(x + '\\')).reduce((a, y) => a + LEFT[y], 0) : LEFT[x] ?? null; };
 const sides = ['Cleanup', 'Reference'].map((title, k) => ({ title, ink: k ? BLUE : WARN, color: k ? 'var(--bl)' : 'var(--or)', addAria: 'Add a folder to ' + title, hint: k ? 'Optional. Nothing is ever deleted here.' : 'Folders to empty, e.g. phone backups',
  zone: dropping ? '2px dashed ' + (k ? 'var(--bl)' : 'var(--or)') : 'none', none: !dropping && !chosen.some((c) => c.side === k), add: () => { const c = CHOSEN.find((x) => x.side === k && !chosen.some((y) => y.name === x.name)); if (c) change([...chosen, { ...c, except: [] }], true); }, target: dropping && !!k, drop: () => change([...adding('Phone 2026-12', DRAG), { side: 1, name: DRAG, at: CL + 'Phone 2026-12', n: '846 files, 620 MB', sample: 'Sent', except: [] }], true),
  cards: chosen.filter((c) => c.side === k).map((c) => { const some = c.except.filter(isFile); return { ...c, remove: () => change(chosen.filter((x) => x !== c), true), removeAria: 'Remove ' + c.name + ' from ' + title, target: dropping && c.name === 'Phone 2026-12', drop: () => change(adding(c.name, DRAG)), pickSub: () => change(adding(c.name, c.sample), !!k), pickAria: 'Ignore a subfolder of ' + c.name,
   some: c.except.length > 0, none: !c.except.length, ign: [...c.except.filter((x) => !isFile(x)).map((x) => { const parts = x.split('\\'), name = parts.pop(), n = sizeOf(x); return { name, note: [parts.join('\\'), n ? files(n) : ''].filter(Boolean).join(' · ') || 'Subfolder', aria: 'Stop ignoring ' + x, remove: () => back(c, [x]) }; }), ...(some.length ? [{ name: files(some.length), note: [...new Set(some.map((x) => x.split('\\').slice(0, -1).join('\\')))].filter(Boolean).join(', ') || 'Not in a subfolder', aria: 'Stop ignoring these files', remove: () => back(c, some) }] : [])] }; }) }));
 const empty = !chosen.some((c) => !c.side);
 const leftOut = chosen.flatMap((c) => c.except.map((x) => ({ c, x }))), ignN = leftOut.reduce((a, { x }) => a + (sizeOf(x) ?? 0), 0);
 const base = { isFolder: false, isFile: true, hasRef: true, noRef: false, refNoteColor: MUT, noteColor: MUT, dis: false, pre: '', fold: null, foldAria: '', chev: '', fade: 1, tip: '', more: '' };

 const leafRow = (id, pad) => {
  const l = LEAF[id], st = stat(id), v = verdict(st, ready(id), busy + (scanning && lp[id] ? ' ' + Math.floor(lp[id] / l.found * 100) + '%' : '')), on = !!sel[id], out = FILES.filter((f) => f.p === id && ex[f.id]).length;
  return { ...base, id, isFolder: true, isFile: false, kind: st.miss ? 'miss' : 'ok', pad, on, chev: open[id] ? '▾' : '▸', fold: fold(id), foldAria: (open[id] ? 'Collapse ' : 'Expand ') + l.name, toggle: () => togLeaf([id], !on), aria: 'Select ' + l.name, focus: () => set({ focus: id }), menuA: menuAt(id, 'Cleanup', l.name, l.path), menuB: menuAt(id, 'Reference', l.ref),
   pre: l.pre, name: l.name, deco: on && !l.miss && !out ? 'line-through' : 'none', note: on ? files(st.found - out) + ' to the Recycle Bin' + (st.ign ? ', ' + num(st.ign) + ' ignored stay' : '') : num(st.found) + ' of ' + num(st.n) + ' found', noteColor: on ? RED : MUT,
   size: l.size, date: '', sym: l.miss ? '≠' : l.diff ? '≈' : '=', symColor: l.miss ? RED : 'var(--mut2)', refPre: l.refPre, refName: l.ref, refNote: l.refNote + (l.diff ? ', ' + l.diff + ' renamed' : ' and names'),
   st: v[0], stBg: v[1], stInk: v[2], bg: bg(id) };
 };
 const fileRow = (f, pad, flat) => {
  const on = fOn(f), ok = f.st === 'ok', same = f.ref === f.name, tone = TONE[ok && !ready(f.p) ? 'chk' : f.st];
  return { ...base, id: f.id, kind: f.st, fade: f.hid ? 0.45 : 1, tip: f.hid ? 'Hidden file: ' + f.name : f.name, pad, on, dis: !ok, toggle: () => togFile(f), aria: 'Select ' + f.name, focus: () => set({ focus: f.id }), menuA: menuAt(f.id, 'Cleanup', f.name, pathOf(f)), menuB: ok ? menuAt(f.id, 'Reference', f.ref) : (e) => e.preventDefault(),
   name: f.name, deco: on && ok ? 'line-through' : 'none', note: on ? 'Goes to the Recycle Bin' : flat ? LEAF[f.p].path.slice(CL.length) : '', noteColor: on ? RED : MUT,
   size: size(f.mb), date: f.date, sym: ok ? (same ? '=' : '≈') : f.st === 'miss' ? '' : '?', symColor: 'var(--mut2)', hasRef: ok, noRef: !ok, refPre: '', refName: f.ref ?? '', more: ALSO[f.id] ? '+' + ALSO[f.id].length + ' copies' : '', refNote: ok ? f.dir.slice(0, -1) + (same ? '' : ', name differs') : f.st === 'miss' ? 'No copy found' : 'Not compared',
   refNoteColor: ok && !same ? WARN : MUT, st: ok ? (ready(f.p) ? '✓ Safe to delete' : busy) : f.st === 'miss' ? '! Missing' : '? Can’t tell', stBg: tone[0], stInk: tone[1], bg: bg(f.id) };
 };
 if (isFiles) {
  const ord = { miss: 0, unk: 1, ok: 2 };
  const key = { status: (f) => ord[f.st], name: (f) => f.name, size: (f) => -f.mb, date: (f) => f.date }[sort];
  rows = FILES.filter((f) => !isIgn(pathOf(f))).sort((a, b) => (key(a) < key(b) ? -1 : key(a) > key(b) ? 1 : 0) * dir).map((f) => fileRow(f, '0px', true));
 } else {
  const kids = ['cam', 'wa', 'ski'].filter((k) => !gone(k)), all = total(kids), v = verdict(all, kids.every(ready), busy), allOn = kids.every((k) => sel[k]);
  const sub = (id, pad) => open[id] ? FILES.filter((f) => f.p === id && !isIgn(pathOf(f))).slice(0, 4).map((f) => fileRow(f, pad)) : [];
  rows = [{ ...leafRow('cam', '0px'), id: 'dec', pre: CL, name: DEC.name, on: allOn, chev: open.dec ? '▾' : '▸', fold: fold('dec'), foldAria: 'Expand or collapse Phone 2026-12', toggle: () => togLeaf(kids, !allOn), aria: 'Select Phone 2026-12', focus: () => set({ focus: 'dec' }), menuA: menuAt('dec', 'Cleanup', DEC.name, DEC.path), menuB: menuAt('dec', 'Reference', DEC.ref), note: num(all.found) + ' of ' + num(all.n) + ' found', noteColor: MUT, st: v[0], stBg: v[1], stInk: v[2], size: DEC.size, refNote: '37 subfolders', bg: bg('dec') }];
  if (open.dec) kids.forEach((k) => { rows.push(leafRow(k, '22px'), ...sub(k, '66px')); });
  rows.push(leafRow('aug', '0px'), ...sub('aug', '44px'));
 }
 if (flt === 'ign') rows = [...leftOut.filter(({ c }) => !c.side).map(({ c, x }) => { const parts = x.split('\\'), name = parts.pop(), f = FILES.find((y) => y.name === name), l = Object.values(LEAF).find((y) => y.name === name); return [name, !f, [f ? '' : files(sizeOf(x) ?? 0), 'in ' + [c.name, ...parts].join('\\')].filter(Boolean).join(', '), f ? size(f.mb) : l ? l.size : '61 MB', 'Ignored by you', WARN, f ? (f.st === 'ok' ? 'Copy found' : 'No copy found') : l ? num(l.found) + ' of ' + num(l.n) + ' found' : 'Not checked, may be your only copy']; }), ...(s.mine ?? MINE).map((m) => [m.name, m.name === 'Screenshots', files(m.n ?? 0) + ', always ignored', '9 MB', 'Ignored by you', WARN, 'Not checked, may be your only copy']), ['Thumbs.db', false, '3 files, made by Windows', '0.2 MB', 'System leftover', MUT, 'Goes with its folder']].map(([name, dir, note, sz, st, stNote, refNote], k) => ({ ...base, id: 'x' + k, kind: 'ign', isFolder: dir, isFile: !dir, pad: '0px', on: false, dis: true, toggle: () => {}, aria: name + ' is ignored', fade: 0.45, tip: name, focus: () => {}, menuA: (e) => e.preventDefault(), menuB: (e) => e.preventDefault(), name, note, deco: 'none', size: sz, date: '', sym: '', symColor: MUT, hasRef: false, noRef: true, refPre: '', refName: '', refNote, st, noteColor: MUT, stBg: stNote === WARN ? 'var(--dropBg)' : TONE.unk[0], stInk: stNote === WARN ? WARN : TONE.unk[1], bg: 'var(--card)' }));
 else if (flt !== 'all') rows = rows.filter((r) => r.kind === flt);
 rows = rows.map((r) => ({ ...r, icon: iconOf(r.name), cell: 'background: ' + r.bg + '; border-bottom: 1px solid var(--line2)' }));
 if (q) rows = rows.filter((r) => (r.name + r.refName).toLowerCase().includes(q.toLowerCase()));

 let nDel = 0, mbDel = 0, wait = 0, hid = 0;
 const gsel = s.gsel ?? { 'g0-1': 1 };
 if (isCmp) {
  Object.keys(LEAF).forEach((id) => { if (sel[id] && !gone(id)) { nDel += stat(id).found; mbDel += LEAF[id].safe; hid += LEAF[id].hid; wait += DONE[id] - lp[id]; } });
  FILES.forEach((f) => { if (isIgn(pathOf(f))) return; if (f.st === 'ok') { if (sel[f.p]) { if (ex[f.id]) { nDel--; mbDel -= f.mb; } } else if (sel[f.id]) { nDel++; mbDel += f.mb; if (!ready(f.p)) wait++; } } });
 }
 // The choice for one file goes before the one for its place.
 const gign = s.gign ?? {}, up = (id) => id.includes('.') ? id.split('.')[0] : id.split('/').slice(0, -1).join('/') || id;
 const ticked = (g, k) => { for (let id = g.id; ; id = up(id)) { const v = gsel[id + '-' + k]; if (v !== undefined) return !!v; if (up(id) === id) return false; } };
 const count = (g, k) => { const on = ticked(g, k), own = [...g.subs.map((b) => [b.n, count(b, k)]), ...g.files.map((f) => [1, ticked(f, k) ? 1 : 0])]; return own.reduce((n, [all, y]) => n + (on ? y - all : y), on ? g.n : 0); };
 const fate = (g, i, k) => { const on = ticked(g, k); return { on, last: !g.twice && !inRef(g) && !on && g.items.filter((x, j) => !ticked(g, j)).length === 1 }; };
 const tickAll = (g, on) => { const n = { ...gsel }; g.items.forEach((i, k) => { if (!i.r) { delete n[g.id + '-' + k]; inner(g).forEach((f) => delete n[f.id + '-' + k]); if (on !== ticked(GROUP[up(g.id)], k)) n[g.id + '-' + k] = on && ticked(GROUP[g.id.split(/[./]/)[0]], k) ? 1 : 0; } }); set({ gsel: n, focus: g.id }); };
 const stateOf = (g, on, last, seen, n) => { const t = !seen ? TONE.chk : on || inRef(g) ? TONE.ok : TONE.unk; return { st: last ? 'Last copy, kept' : !seen ? 'Checking…' : on ? '✓ ' + (n ? num(n) + ' to' : 'To') + ' Recycle Bin' : inRef(g) ? n ? '✓ ' + num(g.n) + ' files safe' : '✓ Safe to delete' : 'Keep one', stBg: t[0], stInk: t[1] }; };
 const gflt = s.gflt ?? 'all', gopen = s.gopen ?? { g0: 1, 'g0/0': 1, 'g0/0/0': 1, 'g0/0/0/0': 1 }, blocks = (isFiles ? GROUPS.flatMap((g) => filesOf(g).length ? filesOf(g) : g).sort((a, b) => gain(b) - gain(a)) : GROUPS).filter((g) => !gign[g.id] && (gflt === 'all' || sideOf(g) === gflt) && (!q || [g.title, ...g.items.map((i) => i.name), ...filesOf(g).map((f) => f.title)].join().toLowerCase().includes(q.toLowerCase())));
 const units = GROUPS.flatMap((g) => g.twice ? g.files : g);
 if (!isCmp) units.forEach((g) => g.items.forEach((i, k) => { const n = g.n > 1 ? count(g, k) : ticked(g, k) ? 1 : 0; nDel += n; mbDel += n / g.n * g.mb; }));
 const shown = (g) => [...g.subs.flatMap((b) => [b, ...(gopen[b.id] ? shown(b) : [])]), ...g.files];
 // Before they are read in full, they only look identical.
 const named = (g, seen) => ({ title: seen ? g.title : g.title.replace('identical files', 'files that look identical'), info: seen ? g.info ?? '' : (g.info ?? '').replace('identical folders', 'folders that look identical').replace('with copies in', 'that look identical, in') });
 const groups = blocks.map((g, at) => {
  const cur = focus === g.id, pick = () => set({ focus: g.id }), many = g.n > 1, opened = many && !!gopen[g.id], seen = read >= TOTAL * (at + 1) / blocks.length;
  return { ...named(g, seen), icon: iconOf(g.title), isFolder: many, isFile: !many, many, cur: many ? 'pointer' : 'default', line: cur ? 'var(--ring)' : 'var(--line)', ring: cur ? 'var(--ring)' : CLEAR, bg: cur ? 'var(--focus)' : 'var(--soft)', free: gain(g) ? (seen ? '' : 'Up to ') + size(gain(g)) + ' to free' : 'Nothing to free', opened, spin: opened ? 90 : 0, open: many ? () => set({ gopen: { ...gopen, [g.id]: !opened }, focus: g.id }) : pick, more: num(g.n) + ' files' + (g.subs.length ? ', ' + inner(g).filter((b) => b.n > 1).length + ' subfolders' : '') ,
   items: g.items.map((i, k) => {
    const { on, last } = fate(g, i, k), some = / of /.test(i.part), n = many ? count(g, k) : 0;
    return { pre: i.pre, name: i.name, spread: i.spread ? 'spread over ' + i.spread + ' subfolders' : '', part: i.part, side: i.r ? 'Reference' : 'Cleanup', sideInk: i.r ? BLUE : WARN, locked: !!i.r, canTick: !i.r && !g.twice, on, dis: last, deco: on && !some ? 'line-through' : 'none', aria: 'Select ' + i.pre + i.name, focus: pick, menu: menuAt(g.id, i.r ? 'Reference' : 'Cleanup', i.name, !i.r && many ? i.pre + i.name : ''),
     toggle: () => { const next = { ...gsel }; if (on) next[g.id + '-' + k] = 0; else next[g.id + '-' + k] = 1; set({ gsel: next, rule: 'none', focus: g.id }); }, ...stateOf(g, on, last, seen, many && (some || (on && n < g.n)) ? n || g.n : 0), ...(i.r ? { st: 'Always kept', stBg: TONE.kept[0], stInk: TONE.kept[1] } : {}) };
   }),
   inside: shown(g).filter((f) => !gign[f.id]).map((f) => {
    const isSub = f.n > 1, on = f.items.some((i, k) => !i.r && (isSub ? count(f, k) > 0 : ticked(f, k))), can = g.items.some((i, k) => ticked(g, k)), n = isSub ? Math.max(...f.items.map((i, k) => count(f, k))) : 0, st = stateOf(f, on, false, seen, isSub ? n || f.n : 0);
    return { name: f.title, note: isSub ? num(f.n) + ' files' : f.also ? 'also named ' + f.also : '', isSub, isFile: !isSub, icon: iconOf(f.title), spin: gopen[f.id] ? 90 : 0, opened: !!gopen[f.id], pad: (f.id.split('/').length - (isSub ? 2 : 1)) * 22 + (isSub ? 0 : f.id.includes('/') ? 4 : 0) + 'px', size: size(f.mb), date: f.part ?? '', on, can, aria: 'Select ' + f.title, toggle: () => tickAll(f, !on), open: () => set({ gopen: { ...gopen, [f.id]: !gopen[f.id] } }), focus: () => set({ focus: f.id }), bg: focus === f.id ? 'var(--focus)' : CLEAR, ...st, ...(!copiesOut(g) ? { st: 'Always kept', stBg: TONE.kept[0], stInk: TONE.kept[1] } : can && !on ? { st: 'Kept', stBg: TONE.unk[0], stInk: TONE.unk[1] } : {}) };
   }) };
 });
 const setRule = (e) => { const rule = e.target.value, n = {}; if (rule !== 'none') units.forEach((g) => { const ref = inRef(g); if (!ref && rule === 'ref') return; const keep = ref ? -1 : rule === 'short' ? 1 : 0; g.items.forEach((i, k) => { if (!i.r && k !== keep) n[g.id + '-' + k] = 1; }); }); set({ gsel: n, rule }); };
 const ignoreDup = () => { const list = Object.keys(GROUP).filter((id) => id.includes('.')), next = list[list.indexOf(focus) + 1] ?? 'g0'; set({ gign: { ...gign, [focus]: 1 }, toast: { name: GROUP[focus].title, chosen: s.chosen, gign }, focus: next }); };

 const side = (r) => ({ label: r ? 'Reference, always kept' : 'Cleanup', bar: r ? 'var(--bl)' : 'var(--or)', ink: r ? BLUE : WARN });
 let p;
 if (focus[0] === 'g') {
  const g = GROUP[focus], many = g.n > 1, where = many && g.items.find((i) => i.at), kind = many ? 'Folders' : kindOf(g.title);
  p = { folder: many, photo: kind === 'Image', video: kind === 'Video', name: g.title, meta: kind + ', ' + size(g.mb) + ' per copy', list: [], others: where ? 'The copies in Reference are in ' + where.spread + ' subfolders of Photos' : '', also: (where?.at ?? []).map(([name, n]) => ({ name, dir: n + ' files' })), rest: where ? 'Show ' + (where.spread - where.at.length) + ' more' : '', canIgnore: !many, ignore: ignoreDup,
   copies: g.items.filter((i) => !many || !i.at).map((i) => { const k = g.items.indexOf(i), { on, last } = fate(g, i, k), word = on ? 'Goes to the Recycle Bin' : last ? 'Last copy, kept' : ''; return { ...side(i.r), path: i.pre + i.name, note: [many ? i.part[0].toUpperCase() + i.part.slice(1) : 'Modified ' + i.part, word].filter(Boolean).join('. '), noteColor: on ? RED : MUT }; }) };
 } else if (focus[0] === 'f' || focus[0] === 'm') {
  const f = FILES.find((x) => x.id === focus), same = f.ref === f.name, kind = kindOf(f.name);
  p = { folder: false, photo: kind === 'Image', video: kind === 'Video', name: f.name, meta: (f.hid ? 'Hidden ' + kind.toLowerCase() : kind) + ', ' + size(f.mb), list: [],
   copies: [{ ...side(0), path: LEAF[f.p].path + '\\' + f.name, note: 'Modified ' + f.date + (f.st === 'miss' ? '. Not in Reference.' : f.st === 'unk' ? '. Could not be compared.' : ''), noteColor: f.st === 'ok' ? MUT : RED }].concat(f.ref ? [{ ...side(1), path: RF + f.dir + f.ref, note: same ? 'Same name' : 'Same content, name differs', noteColor: same ? MUT : WARN }] : f.st === 'unk' ? [{ ...side(1), label: 'Reference, same size', path: RF + '2026\\Lake\\Sunday.gpx', note: 'Only online. Download it, then scan again to compare them.', noteColor: WARN }] : []) };
 } else {
  const l = focus === 'dec' ? DEC : LEAF[focus], pct = l.found === l.n ? '100%' : (Math.floor(l.found / l.n * 1000) / 10) + '%';
  p = { folder: true, photo: false, video: false, pct: pct + ' found', barW: pct, found: num(l.found) + ' of ' + files(l.n), name: l.name, meta: 'Folder, ' + l.size, list: [],
   copies: [{ ...side(0), path: l.path, note: '', noteColor: MUT }, { ...side(1), path: focus === 'ski' ? RF + '2026\\Ski' : 'K:\\Photos, ' + l.refNote, note: l.diff ? l.diff + ' names differ' : 'Same structure and names', noteColor: l.diff ? WARN : MUT }] };
 }
 if (LEAF[focus] && !ready(focus)) { const c = Math.floor(lp[focus] / LEAF[focus].found * 100) + '%'; p = { ...p, pct: c + ' checked', barW: c, found: num(lp[focus]) + ' of ' + num(LEAF[focus].found) + ' matches read in full' }; }
 const also = isCmp ? ALSO[focus] ?? [] : [], cut3 = also.length > 3 && s.allOf !== focus;
 if (isCmp) p = { ...p, others: also.length ? also.length + ' more copies in Reference' : '', also: (cut3 ? also.slice(0, 3) : also).map((x) => ({ name: x.split('\\').pop(), dir: x.slice(0, x.lastIndexOf('\\')) })), rest: cut3 ? 'Show ' + (also.length - 3) + ' more' : '', showAll: () => set({ allOf: focus }) };
 const here = !isCmp ? '' : focus[0] === 'f' || focus[0] === 'm' ? pathOf(FILES.find((x) => x.id === focus)) : (LEAF[focus] ?? DEC).path;
 if (isCmp && LEAF[focus] && stat(focus).ign) p.copies[0] = { ...p.copies[0], note: files(stat(focus).ign) + ' ignored, they stay here', noteColor: WARN };
 const lack = isCmp ? missingAt(focus) : 0;
 p = { canCopy: lack > 0, copyLabel: LEAF[focus] || focus === 'dec' ? 'Copy ' + num(lack) + ' missing files…' : 'Copy to Reference…', copy: () => ask(LEAF[focus] || focus === 'dec' ? 'all' : focus), shown: p.photo || p.video, tile: !p.folder && !p.photo && !p.video, mid: p.photo || p.video || p.folder ? 'auto' : 'center', icon: iconOf(p.name), pct: '', barW: '0%', found: '', canIgnore: !!split(here)[1], ignore: () => ignoreNow(here, focus), ...p, file: p.photo || p.video, hasList: p.list.length > 0 };

 const parts = [];
 if (nDel) parts.push('Move ' + files(nDel) + ' to the Recycle Bin, ' + size(mbDel) + ' freed');
 const mark = (k) => isFiles && sort === k ? (dir > 0 ? '↓' : '↑') : '';
 const by = (k) => () => set({ sort: k, dir: sort === k ? -dir : 1, view: 'files', sel });
 const on = 'var(--segOn)', off = CLEAR;
 const m = s.menu !== undefined ? s.menu : P.startMenu ? { id: 'wa', side: 'Cleanup', name: 'WhatsApp Images', path: LEAF.wa.path, x: 502, y: 476 } : null;
 const sum = total(Object.keys(LEAF));
 const off2 = s.offRules ?? {}, mine = s.mine ?? MINE;
 const some = (n) => ({ n: n ? files(n) : 'None here', nInk: n ? 'var(--ink)' : MUT });
 const rule = (name, why, n) => ({ name, why, ...some(n), ...(off2[name] ? { n: 'Off', nInk: MUT } : {}), canTick: true, mine: false, on: !off2[name], aria: 'Ignore ' + name, toggle: () => set({ offRules: { ...off2, [name]: !off2[name] }, late: true }), remove: null });
 const aside = ignN + mine.reduce((a, m) => a + (m.n ?? 0), 0) + (off2[LEFTOVERS] ? 0 : 3);
 const draft = s.draft ?? '', dv = draft.trim().replace(/([^:\\/])[\\/]+$/, '$1'), broad = !!dv && !dv.replace(/[*?.\\/\s]/g, ''), hits = dv && !broad ? FILES.filter((f) => matcher(dv)(LEAF[f.p].path + '\\' + f.name)).length : 0, hid1 = (f) => matcher(dv)(LEAF[f.p].path + '\\' + f.name), away = !!dv && !broad && FILES.some((f) => f.ref && !hid1(f) && matcher(dv)(RF + f.dir + f.ref));
 const addRule = (name) => (mine.some((x) => x.name === name) ? mine : [{ name, n: hits }, ...mine]);
 const ignored = [
  { title: 'Added by you.', hint: 'Not checked, and never deleted.', none: !mine.length, rows: mine.map((m) => ({ name: m.name, why: meaning(m.name), ...some(m.n), canTick: false, mine: true, on: true, aria: 'Stop ignoring ' + m.name, toggle: null, remove: () => set({ mine: mine.filter((x) => x !== m), late: true }) })) },
  { title: 'By default.', hint: 'Untick a line to check these files too. A folder you add yourself is always checked.', none: false, rows: [{ ...rule(SYSTEM, 'Never deleted. A copy there does not count', 0), list: 'C:\\Windows, C:\\Program Files, C:\\Program Files (x86), C:\\ProgramData, C:\\Users\\You\\AppData, System Volume Information' }, rule(HIDDEN, 'Only in Duplicates. Mostly files of programs and projects', 1204), rule(LEFTOVERS, 'Made by Windows and macOS. They go with their folder', 3)] }
 ];
 const copyNow = () => { clearInterval(this.timer2); set({ copy: { ...cp, step: 'run', at: 0 } }); this.timer2 = setInterval(() => { const c = this.state.copy, at = (c.at ?? 0) + 0.04; if (at < 1) return this.setState({ copy: { ...c, at } }); clearInterval(this.timer2); this.setState({ copy: { ...c, step: 'done' }, ...(c.out && c.add === false ? {} : { got: [...(this.state.got ?? []), c.id] }), ...(c.out && c.add !== false ? { chosen: [...chosen, { side: 1, name: SORT, at: 'D:\\', n: files(c.n) + ', ' + size(c.mb), sample: 'Phone 2026-12', except: [] }] } : {}) }); }, 120); };
 const share = cp?.at ?? 0.42, sure = cp && Math.floor(cp.n * share), one = cp && cp.n === 1, first = cp && (FILES0.find((f) => f.id === cp.id) ?? FILES0[0]).name, them = one ? 'It' : 'They';
 const shownRows = flt === 'all' ? sum.n : flt === 'ok' ? sum.found : flt === 'miss' ? sum.miss : flt === 'unk' ? sum.n - sum.found - sum.miss : aside;
 const exportCsv = () => set({ toast: { text: num(isCmp ? shownRows : 5194) + ' rows saved in ' + (isCmp ? flt === 'miss' ? 'Missing files' : 'SleekTwin' : 'Duplicates') + '.csv', open: true } });
 return {
  copying: !!cp, cpAsk: cp?.step === 'ask', cpRun: cp?.step === 'run', cpDone: cp?.step === 'done', cpClose: () => { clearInterval(this.timer2); set({ copy: null }); }, cpGo: copyNow,
  cpTitle: !cp ? '' : cp.step === 'ask' ? 'Copy ' + (one ? first : num(cp.n) + ' missing files') + '?' : cp.step === 'run' ? 'Copying ' + (one ? first : files(cp.n)) : '✓ ' + files(cp.n) + ' copied',
  cpOut: !!cp?.out, cpAdd: cp?.add ?? true, cpToggle: () => set({ copy: { ...cp, add: cp.add === false } }), cpChange: () => set({ copy: { ...cp, out: !cp.out } }), cpDir: cp?.out ? 'D:\\' : 'K:\\Photos\\', cpFree: 'New folder. ' + (cp?.out ? '1.2 TB' : '480 GB') + ' free', cpElse: 'Otherwise the ' + (one ? 'file is copied, but still shows' : 'files are copied, but still show') + ' as Missing.',
  cpNow1: cp?.out && cp.add !== false ? 'This folder is now in Reference.' : '',
  cpSub: !cp ? '' : cp.step === 'ask' ? size(cp.mb) + '. ' + (one ? 'The original stays' : 'The originals stay') + ' in Cleanup.' : cp.step === 'run' ? 'To ' + (cp.out ? 'D:\\' : 'K:\\Photos\\') + SORT : (one ? 'The copy is identical to its original.' : 'Each copy is identical to its original.'),
  cpKeep: them + (one ? ' keeps its folder: ' : ' keep their folders, for example '), cpPath: 'Phone 2026-12\\Camera\\' + first, cpBtn: 'Copy ' + files(cp?.n ?? 0), cpUnk: cp?.id === 'all' ? '1 file could not be read, so it is not copied.' : '',
  cpNext: cp?.out && cp.add === false ? (one ? 'It still shows' : 'They still show') + ' as Missing, because this folder is not in Reference.' : 'You can move ' + (one ? 'it' : 'them') + ' anywhere in Reference: the next scan finds ' + (one ? 'it' : 'them') + ' by content.', cpW: Math.round(share * 100) + '%', cpCount: cp ? num(sure) + ' of ' + files(cp.n) + ', ' + Math.round(cp.mb * share) + ' of ' + size(cp.mb) : '', cpNow: 'Camera\\VID_0112.mp4', cpTime: 'A few seconds left', toastAct: s.toast?.open ? 'Show in folder' : 'Undo',
  ...SHARED, ignored, panel: s.panel ?? P.startPanel ?? false, openPanel: () => set({ panel: true, menu: null }), closePanel: () => set({ panel: false }), late: s.late ?? false, notLate: !s.late, scanNow: () => { if (this.timer) clearInterval(this.timer); set({ panel: false, late: false, stale: false, lp: { ski: 0, wa: 0, cam: 0, aug: 0 }, paused: false, sel }); this.run(); }, rulesNote: mine.length ? 'Always: ' + mine.map((m) => m.name).join(', ') : 'Nothing added by you', aside: files(aside + (isCmp || off2[HIDDEN] ? 0 : 1204)) + ' in this scan', sides, dropping, empty, ready: !empty, scanLabel: empty ? 'Scan' : scanning ? 'Pause' : checking ? 'Resume' : 'Scan again', scanIcon: empty || !checking ? '' : scanning ? 'M4.8 3.2v7.6M9.2 3.2v7.6' : 'M4.4 2.9v8.2L11 7z', scanFade: empty ? 0.5 : 1, startOver: () => change([], false, { stale: false, toast: { text: 'Both lists were emptied. Your files are not touched.', chosen } }),
  toast: s.toast ? s.toast.text ?? s.toast.name + ' is ignored for now.' : s.toast !== undefined ? '' : P.startTriage ? FILES[1].name + ' is ignored for now.' : P.startEmpty ? 'Both lists were emptied. Your files are not touched.' : '', undo: () => set(s.toast?.open ? { toast: null } : { chosen: s.toast ? s.toast.chosen : CHOSEN, gign: s.toast?.gign ?? s.gign, toast: null }),
  draft, setDraft: (e) => set({ draft: e.target.value }), draftBad: !dv || broad, draftFade: !dv || broad ? 0.5 : 1, draftInk: broad ? RED : dv ? 'var(--ink)' : MUT, addDraft: () => { if (dv && !broad) set({ mine: addRule(dv), draft: '', ...(away ? { late: true } : {}) }); },
  draftHelp: broad ? 'This would ignore everything.' : dv ? meaning(dv) + '. ' + (hits ? 'Ignores ' + files(hits) + ' in Cleanup.' : away ? '' : 'None in Cleanup.') + (away ? (hits ? ' It also leaves' : 'It leaves') + ' out copies in Reference, so a new scan is needed.' : '') : '', examples: !dv,
  checking, checkPct: Math.floor(20 + read / TOTAL * 80), checkW: (20 + read / TOTAL * 80).toFixed(1) + '%', checkInk: scanning ? 'var(--bl)' : 'var(--ctl)',
  rescan: () => { if (scanning) { clearInterval(this.timer); return set({ paused: true, lp }); } set({ stale: false, lp: checking ? lp : { ski: 0, wa: 0, cam: 0, aug: 0 }, paused: false, sel }); this.run(); }, scanNote: empty ? '' : s.stale ? 'Scan again to update the results' : checking ? '' : 'Last scan today at 21:40',
  vars: css(isDark ? DARK : LIGHT, isDark), isDark, isLight: !isDark, flip: () => set({ theme: isDark ? 'light' : 'dark' }), flipLabel: isDark ? 'Switch to light mode' : 'Switch to dark mode',
  isCmp, isDup: !isCmp, isFiles, isFolders: !isFiles, toCmp: () => set({ mode: 'cmp' }), toDup: () => set({ mode: 'dup' }), toFolders: () => set({ view: 'folders', sel }), toFiles: () => set({ view: 'files', sel }),
  cmpBg: isCmp ? on : off, dupBg: isCmp ? off : on, foldersBg: isFiles ? off : on, filesBg: isFiles ? on : off,
  headline: empty ? 'Choose your folders' : isCmp ? sum.miss ? files(sum.miss) + (sum.miss === 1 ? ' is' : ' are') + ' not in Reference' + (checking ? ' so far' : '') : '1 file could not be checked' : '8.9 GB can be freed', subline: empty ? 'Then scan to see what is safe to delete.' : scanning ? Math.floor(20 + read / TOTAL * 80) + '%, about 5 minutes left' : checking ? 'Paused at ' + Math.floor(20 + read / TOTAL * 80) + '%. ' + files(TOTAL - read) + ' left to check.' : isCmp ? num(sum.found) + ' of ' + num(sum.n) + ' found, 1 could not be read. 8.9 GB can be freed.' : 'One copy of everything always stays.',
  chips: [['all', 'All', num(sum.n)], ['ok', 'Safe', num(Math.min(read + nGot, sum.found))], ['miss', 'Missing', num(sum.miss)], checking ? ['chk', busy.replace('…', ''), num(TOTAL - read)] : ['unk', 'Can’t tell', num(sum.n - sum.found - sum.miss)], ['ign', 'Ignored', num(aside)]].map(([k, label, n]) => ({ label, n, on: flt === k, line: flt === k ? 'var(--ink)' : 'var(--line)', pick: () => set({ flt: k }), apart: k === 'ign' })),
  treeLabel: isCmp ? 'Tree' : 'Folders', gchips: [['all', 'All'], ['both', 'In both'], ['clean', 'Only in Cleanup'], ['ref', 'Only in Reference']].map(([k, label]) => [k, label, GROUPS.flatMap((g) => isFiles && filesOf(g).length ? filesOf(g) : g).filter((g) => k === 'all' || sideOf(g) === k).length]).map(([k, label, n]) => ({ label, n, on: gflt === k, line: gflt === k ? 'var(--ink)' : 'var(--line)', pick: () => set({ gflt: k }) })),
  rows, groups, p, q, setQ: (e) => set({ q: e.target.value }), rule: s.rule ?? 'none', setRule,
  listNote: 'Files that exist only in Reference are not listed. ' + (isFiles ? 'Sample data, ' + FILES.length + ' files.' : 'Sample data, 4 files per folder at most.'),
  sortName: by('name'), sortSize: by('size'), sortDate: by('date'), sortStatus: by('status'), mName: mark('name'), mSize: mark('size'), mDate: mark('date'), mStatus: mark('status'),
  act: parts.length ? parts.join(', ') : 'Nothing selected', actNote: wait ? files(wait) + ' still to check. They move only after that.' : parts.length ? 'Nothing is deleted in Reference.' : 'Tick a folder or a file in Cleanup.',
  hasDel: nDel > 0, hasCopy: isCmp && sum.miss > 0, copyLabel: 'Copy ' + num(sum.miss) + ' missing ' + (sum.miss === 1 ? 'file' : 'files') + '…', copyDis: scanning, copyFade: scanning ? 0.5 : 1, copyTip: scanning ? 'After the scan' : '', copyAll: () => ask('all'), exportCsv, delLabel: 'Move ' + num(nDel) + ' to Recycle Bin…',
  menu: m ? { on: true, canCopy: m.side === 'Cleanup' && isCmp && (missingAt(m.id) > 0), copyLabel: isFile(m.name) ? 'Copy to Reference…' : 'Copy ' + num(missingAt(m.id)) + ' missing files to Reference…', copy: () => ask(isFile(m.name) ? m.id : 'all'), isOnly: isFile(m.name) && missingAt(m.id) > 0,  canIgnore: m.side === 'Cleanup' && !!m.path && !!split(m.path)[1], ignore: () => ignoreNow(m.path, m.id), ignoreName: () => set({ menu: null, panel: true, draft: m.name }), leaveNote: 'Until you remove ' + split(m.path ?? '')[0] + ' from the list', everyLabel: 'Always ignore “' + m.name + '”…', everyNote: 'Every ' + (isFile(m.name) ? 'file' : 'folder') + ' with this name, from now on', side: m.side, name: m.name, ink: m.side === 'Reference' ? BLUE : WARN, x: m.x + 'px', y: m.y + 'px' } : { on: false, canCopy: false, copyLabel: '', copy: null, isOnly: false, canIgnore: false, ignore: null, ignoreName: null, leaveNote: '', everyLabel: '', everyNote: '', side: '', name: '', ink: '', x: '0px', y: '0px' }, closeMenu: (e) => { e.preventDefault(); set({ menu: null }); },
  asking: (s.ask ?? P.startAsk ?? false) && nDel > 0, ask: () => set({ ask: true }), cancel: () => set({ ask: false }),
  dlgHidden: hid ? files(hid).replace(/ (files?)$/, ' hidden $1') + ' included.' : '', dlgTitle: 'Move ' + files(nDel) + ' to the Recycle Bin?', dlgFree: size(mbDel) + ' freed. Every file has an identical copy that stays.'
 };
 }
}
