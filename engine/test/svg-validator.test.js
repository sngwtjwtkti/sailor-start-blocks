const { validateSvg } = require('../src/assets/svg.js');
let pass = 0, fail = 0; const ok = (n, c, d) => { if (c) pass++; else { fail++; console.log('FAIL', n, d === undefined ? '' : d); } };
const good = '<svg viewBox="0 0 64 64"><defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff"/><stop offset="1" stop-color="var(--c1)"/></linearGradient></defs><path d="M10 50 L32 8 L54 50 Z" fill="url(#g)" stroke="var(--ink)" stroke-width="2.5" stroke-linejoin="round"/><circle cx="32" cy="34" r="6" fill="var(--c3)"/></svg>';
let r = validateSvg(good, 'k1');
ok('good svg accepted', r.ok, r.errors);
ok('ids are namespaced', r.ok && r.svg.includes('id="k1_g"') && r.svg.includes('url(#k1_g)') && !r.svg.includes('<svg'));
ok('stats reported', r.ok && r.stats.shapes === 2);
const bad = {
  script: '<path d="M0 0"/><script>alert(1)</script>',
  onclick: '<circle cx="5" cy="5" r="3" onclick="x()"/>',
  external: '<circle cx="5" cy="5" r="3" fill="url(https://evil.com/x)"/>',
  jsurl: '<path d="M0 0" fill="javascript:alert(1)"/>',
  image: '<image href="https://x.com/a.png"/><circle cx="5" cy="5" r="3"/>',
  use: '<use href="#a"/><circle id="a" cx="5" cy="5" r="3"/>',
  text: '<text x="1" y="1">hi</text><circle cx="5" cy="5" r="3"/>',
  style: '<style>*{fill:red}</style><circle cx="5" cy="5" r="3"/>',
  styleAttr: '<circle cx="5" cy="5" r="3" style="fill:url(//e.com)"/>',
  entity: '<circle cx="5" cy="5" r="3" fill="&#35;f00"/>',
  comment: '<!-- hi --><circle cx="5" cy="5" r="3"/>',
  foreign: '<foreignObject><div/></foreignObject><circle cx="5" cy="5" r="3"/>',
  badPath: '<path d="M0 0 <script>"/>',
  singleQuote: "<circle cx='5' cy='5' r='3'/>",
  unclosed: '<g><circle cx="5" cy="5" r="3"/>',
  mismatch: '<g><circle cx="5" cy="5" r="3"/></path>',
  missingRef: '<circle cx="5" cy="5" r="3" fill="url(#nope)"/>',
  empty: '<g></g>',
  badColor: '<circle cx="5" cy="5" r="3" fill="red"/>',
  badOpacity: '<circle cx="5" cy="5" r="3" opacity="5"/>',
  hugeBlur: '<defs><filter id="f"><feGaussianBlur stdDeviation="90"/></filter></defs><circle cx="5" cy="5" r="3" filter="url(#f)"/>',
  filterExternal: '<circle cx="5" cy="5" r="3" filter="url(http://e.com/f)"/>',
  unknownAttr: '<circle cx="5" cy="5" r="3" href="x"/>',
  transformJs: '<g transform="translate(1,2) javascript:x"><circle cx="5" cy="5" r="3"/></g>',
  tooLong: '<path d="' + 'M1 1 L2 2 '.repeat(2000) + '"/>',
  deep: '<g><g><g><g><g><g><g><g><g><circle cx="5" cy="5" r="3"/></g></g></g></g></g></g></g></g></g>'
};
for (const [k, v] of Object.entries(bad)) { const x = validateSvg('<svg>' + v + '</svg>', 'z'); ok('rejects ' + k, !x.ok, x.ok ? x.svg.slice(0, 120) : ''); }
const mini = validateSvg('<rect x="1" y="1" width="10" height="10" fill="#abc" opacity="0.5"/>', 'z'); ok('short hex + opacity ok', mini.ok, mini.errors);
console.log(fail ? 'FAILED' : 'ALL PASSED', pass + ' passed, ' + fail + ' failed'); process.exit(fail ? 1 : 0);
