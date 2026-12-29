import base64, json, os, re, shutil, sys
here = os.path.dirname(os.path.abspath(__file__)); A = '/config/Desktop/Projects/WadSpaces/assets'
r = lambda p: open(os.path.join(here, p), encoding='utf-8').read()
code = r('core.js') + r('shell.js') + r('inner.js') + r('apps.js')
img = {f[:-5]: 'data:image/webp;base64,' + base64.b64encode(open(f'{here}/img/{f}', 'rb').read()).decode() for f in sorted(os.listdir(here + '/img')) if f.endswith('.webp')}
for k, p in {'mark': 'brand/wadspaces-icon-dark-transparent.svg', 'github': 'icons/web/github.svg', 'claude': 'icons/web/claude.svg'}.items():
    img[k] = 'data:image/svg+xml;base64,' + base64.b64encode(open(f'{A}/{p}', 'rb').read()).decode()
img['github'] = 'data:image/svg+xml;base64,' + base64.b64encode(re.sub(r'<svg ', '<svg fill="#f5f2fa" ', re.sub(r'fill="[^"]*"', '', open(f'{A}/icons/web/github.svg').read()), count=1).encode()).decode()
used = {k: v for k, v in img.items() if k.startswith('w-') or f"'{k}'" in code}
mine = {
 'phone': '<path d="M22 16.9v3a2 2 0 0 1-2.2 2 19.8 19.8 0 0 1-8.6-3.1 19.5 19.5 0 0 1-6-6A19.8 19.8 0 0 1 2.1 4.2 2 2 0 0 1 4.1 2h3a2 2 0 0 1 2 1.7c.1 1 .4 1.9.7 2.8a2 2 0 0 1-.5 2.1L8.1 9.9a16 16 0 0 0 6 6l1.3-1.3a2 2 0 0 1 2.1-.4c.9.3 1.8.5 2.8.7a2 2 0 0 1 1.7 2z"/>',
 'message': '<path d="M21 11.5a8.5 8.5 0 0 1-12.3 7.6L3 21l1.9-5.7A8.5 8.5 0 1 1 21 11.5z"/>',
 'torch': '<path d="M18 6c0 2-2 2-2 4v10a2 2 0 0 1-2 2h-4a2 2 0 0 1-2-2V10c0-2-2-2-2-4V2h12zM6 6h12M12 12v1"/>',
 'delete': '<path d="M20 5H9l-7 7 7 7h11a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2zM17 9l-6 6M11 9l6 6"/>',
 'shift': '<path d="M9 19h6v-6h5l-8-9-8 9h5z"/>', 'enter': '<path d="M20 5v7a3 3 0 0 1-3 3H5M9 11l-4 4 4 4"/>',
 'pause': '<path d="M8 5v14M16 5v14" stroke-width="4"/>', 'next': '<path d="m5 5 10 7-10 7zM19 5v14"/>', 'prev': '<path d="m19 5-10 7 10 7zM5 5v14"/>',
 'share': '<path d="M12 15V3M7 8l5-5 5 5M5 13v6a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2v-6"/>', 'grid': '<rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/>'}
mine['phone-off'] = '<g transform="rotate(135 12 12)">' + mine['phone'] + '</g>'
icons = {}
for f in sorted(os.listdir(A + '/lucide')):
    n = f[:-4]
    if f.endswith('.svg') and n not in mine and (f"'{n}'" in code):
        s = open(f'{A}/lucide/{f}').read(); icons[n] = re.sub(r'\s+', ' ', re.search(r'<svg[^>]*>(.*)</svg>', s, re.S).group(1)).strip()
icons.update(mine)
want = set(re.findall(r"ic\('([\w-]+)'", code)) | set(re.findall(r"\[\[?'([a-z][\w-]+)','[A-Z]", code))
print('missing icons:', sorted(w for w in want if w not in icons)); print('missing pictures:', sorted(k for k in re.findall(r"'((?:a|s)-[\w-]+)'", code) if k not in img))
# only what's in the page is counted: the pictures are last, so the code stays readable
out = r('page.html').replace('/*STYLE*/', r('style.css')).replace('/*CODE*/', code).replace('/*DATA*/', 'const IMG=' + json.dumps(used, indent=0) + ';\nconst ICONS=' + json.dumps(icons, indent=0) + ';')
out_dir = here + '/out'; os.makedirs(out_dir, exist_ok=True)
open(out_dir + '/index.html', 'w', encoding='utf-8').write(out)
# the same page for a phone without internet: the fonts come from beside it
face = '<style>\n'; assert out.count(face) == 1
os.makedirs(out_dir + '/serve', exist_ok=True)
for f in ('Inter-Variable.ttf', 'SpaceGrotesk-Variable.ttf'): shutil.copy(f'{A}/fonts/{f}', out_dir + '/serve/')
open(out_dir + '/serve/index.html', 'w', encoding='utf-8').write(out.replace(face, face + "@font-face{font-family:Inter;src:url(Inter-Variable.ttf);font-weight:100 900}@font-face{font-family:'Space Grotesk';src:url(SpaceGrotesk-Variable.ttf);font-weight:300 700}\n"))
if '--desktop' in sys.argv: open('/config/Desktop/WadOS mobile spike.html', 'w', encoding='utf-8').write(out)
print(len(out) // 1024, 'KB')
