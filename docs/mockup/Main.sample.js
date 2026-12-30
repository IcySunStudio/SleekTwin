const CL = 'E:\\Backup\\', RF = 'K:\\Photos\\';
const LIGHT = { chrome: '#E9ECF0', card: '#FFFFFF', soft: '#F4F6F8', pop: '#FFFFFF', ink: '#1B1F24', mut: '#59626E', mut2: '#4A5260', line: '#DFE4E9', line2: '#EEF1F4', ctl: '#C9D0D8', seg: '#E9ECF0', segOn: '#FFFFFF', focus: '#EDF2F9', ring: '#2F7BDE', or: '#D97706', orInk: '#9A4A05', bl: '#2F7BDE', blInk: '#1D5FBF', dropBg: '#FBEBD8', okBg: '#DDF3E6', okInk: '#135C36', missBg: '#FBE3E1', missInk: '#98201A', unkBg: '#E4E8ED', unkInk: '#3D4550', keptBg: '#E1ECFB', keptInk: '#184F9E', prim: '#1B1F24', primInk: '#FFFFFF', dang: '#A3201A', dangLine: '#E0A29D', bar: '#1B7F4B', barBg: '#F2C4C0' };
const DARK = { chrome: '#14171A', card: '#1D2125', soft: '#262B30', pop: '#2A2F35', ink: '#E8EBEE', mut: '#A2ABB5', mut2: '#B4BCC5', line: '#31373D', line2: '#282D33', ctl: '#474F58', seg: '#14171A', segOn: '#363D45', focus: '#28323F', ring: '#6AA5F0', or: '#EF9F4A', orInk: '#F2AE66', bl: '#6AA5F0', blInk: '#8DBCF6', dropBg: '#46331F', okBg: '#1B3A2A', okInk: '#8EDDB0', missBg: '#47211F', missInk: '#F6ACA6', unkBg: '#343B43', unkInk: '#C8CFD7', keptBg: '#1F3450', keptInk: '#A6CBFA', prim: '#E8EBEE', primInk: '#14171A', dang: '#C2352D', dangLine: '#7D3E39', bar: '#4FBF84', barBg: '#5B302C' };
// Shared by many elements of the page.
const SHARED = { btn: 'font: inherit; border: 1px solid var(--ctl); background: var(--card); color: var(--ink)', cut: 'overflow: hidden; text-overflow: ellipsis; white-space: nowrap', plain: 'font: inherit; padding: 0; border: 0; background: none', folderIcon: 'M1.5 4.5A1.5 1.5 0 0 1 3 3h3.6l1.9 2H15a1.5 1.5 0 0 1 1.5 1.5v7A1.5 1.5 0 0 1 15 15H3a1.5 1.5 0 0 1-1.5-1.5z', itemR: 'display: flex; align-items: center; gap: 10px; font: inherit; text-align: left; padding: 6px 12px 6px 8px; border: 0; border-radius: 6px; background: transparent; color: var(--ink); white-space: nowrap', item: 'font: inherit; text-align: left; padding: 7px 10px; border: 0; border-radius: 6px; background: transparent; color: var(--ink)', pill: 'display: inline-block; white-space: nowrap; padding: 3px 8px; border-radius: 6px; font-size: 12px; font-weight: 500', disc: 'width: 26px; height: 26px; flex-shrink: 0; border-radius: 13px; color: #FFFFFF; font-weight: 600; display: flex; align-items: center; justify-content: center', shade: 'position: absolute; inset: 0; display: flex; align-items: center; justify-content: center; background: rgba(0,0,0,0.5)', tile: 'width: 32px; height: 32px; padding: 0; border: 0; border-radius: 8px; background: transparent; color: var(--mut2); display: flex; align-items: center; justify-content: center', small: 'width: 22px; height: 22px; flex-shrink: 0; padding: 0; border: 0; border-radius: 6px; background: transparent; font: inherit; color: var(--mut); display: flex; align-items: center; justify-content: center', head: 'text-align: left; border-bottom: 1px solid var(--line)', sort: 'font: inherit; padding: 0; border: 0; background: none; font-weight: 600; font-size: 12px', main: 'font: inherit; font-weight: 600; border: 0; border-radius: 8px; background: var(--prim); color: var(--primInk)', tick: 'width: 16px; height: 16px; margin: 0; accent-color: var(--prim)', row: 'display: flex; align-items: center', col: 'display: flex; flex-direction: column', hush: 'font-size: 12px; color: var(--mut)', hint: 'font-size: 12px; color: var(--mut2)', body: 'flex: 1; min-width: 0', num: 'white-space: nowrap; font-variant-numeric: tabular-nums', low: 'box-shadow: 0 10px 28px rgba(0,0,0,0.28); position: absolute' };
const css = (t, dark) => 'color-scheme: ' + (dark ? 'dark' : 'light') + '; ' + Object.keys(t).map((k) => '--' + k + ': ' + t[k]).join('; ');
const LEAF0 = {
 cam: { name: 'Camera', pre: '', path: CL + 'Phone 2026-12\\Camera', hid: 9, n: 1204, found: 1191, miss: 12, safe: 3790, size: '4.1 GB', ref: 'Photos', refPre: 'K:\\', refNote: '22 subfolders', diff: 8 },
 wa: { name: 'WhatsApp Images', pre: '', path: CL + 'Phone 2026-12\\WhatsApp Images', hid: 3, n: 846, found: 846, miss: 0, ign: 409, safe: 620, size: '620 MB', ref: 'Photos', refPre: 'K:\\', refNote: '14 subfolders', diff: 231 },
 ski: { name: 'Ski trip', pre: '', path: CL + 'Phone 2026-12\\Ski trip', hid: 2, n: 310, found: 310, miss: 0, safe: 1100, size: '1.1 GB', ref: 'Ski', refPre: '…\\2026\\', refNote: 'same structure', diff: 0 },
 aug: { name: 'Phone 2026-08', pre: CL, path: CL + 'Phone 2026-08', hid: 14, n: 1020, found: 1020, miss: 0, safe: 3400, size: '3.4 GB', ref: 'Photos', refPre: 'K:\\', refNote: '31 subfolders', diff: 64 }
};
const MB = { cam: 4100, wa: 620, ski: 1100, aug: 3400 }, LEFTOVER = { wa: 1, aug: 2 };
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
 { title: '124 identical files', mb: 210, n: 124, items: [{ pre: CL + 'Phone 2026-08\\', name: 'Download', part: '124 of 131 files' }, { pre: CL + 'Phone 2026-12\\', name: 'Download', part: '124 of 160 files' }], files: [['VID_0031.mp4', 48, '2026-05-14', ''], ['IMG_0077.jpg', 3.2, '2026-05-14', '']] },
 { title: 'WhatsApp Sent', info: 'identical folders, 96 files', mb: 58, n: 96, items: [{ r: 1, pre: RF + 'Messages\\', name: 'Sent 2026', part: 'all its files' }, { pre: CL + 'Phone 2026-08\\', name: 'WhatsApp Sent', part: 'all its files' }, { pre: CL + 'Phone 2026-12\\WhatsApp Images\\', name: 'Sent', part: 'all its files' }], files: [['IMG-20260702-WA0001.jpg', 0.9, '2026-07-02', '']] },
 { title: '2 files', info: 'with copies in the same folder', twice: 1, mb: 45.1, n: 2, items: [{ pre: CL + 'Phone 2026-12\\', name: 'Camera', part: '4 of 1,204 files' }], files: [['VID_0112.mp4', 42, '2026-12-06', '', 'VID_0112 (1).mp4'], ['IMG_0412.jpg', 3.1, '2026-12-03', '', 'IMG_0412 (1).jpg']] },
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

