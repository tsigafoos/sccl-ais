#!/usr/bin/env python3
# Turns src/sys.rt into a rustc-compilable sys.rs: the `safe fn` imports (slices as two C
# parameters, as Rattle passes them) become raw externs in `mod raw` plus safe wrappers.
import re, sys
src = open(sys.argv[1]).read()
m = re.search(r'unsafe extern "C" \{\n(.*?)\n\}\n', src, re.S)
raw, shims = [], []
for d in re.finditer(r'safe fn (\w+)\((.*?)\)( -> [^;]+)?;', m.group(1)):
    name, params, ret = d.group(1), d.group(2), d.group(3) or ''
    rp, call = [], []
    for p in filter(None, (x.strip() for x in params.split(','))):
        n, t = (x.strip() for x in p.split(':', 1))
        s = re.fullmatch(r'&(mut )?\[(\w+)\]', t)
        if s:
            ptr = '*mut' if s.group(1) else '*const'
            rp += [f'{n}: {ptr} {s.group(2)}', f'{n}l: usize']
            call += [f'{n}.as_mut_ptr()' if s.group(1) else f'{n}.as_ptr()', f'{n}.len()']
        else:
            rp.append(f'{n}: {t}'); call.append(n)
    raw.append(f'    pub fn {name}({", ".join(rp)}){ret};')
    shims.append(f'fn {name}({params}){ret} {{ unsafe {{ raw::{name}({", ".join(call)}) }} }}')
out = src[:m.start()] + 'mod raw {\n    unsafe extern "C" {\n' + '\n'.join(raw) + '\n    }\n}\n' + '\n'.join(shims) + '\n' + src[m.end():]
print(re.sub(r'^\s*#\[unconfined\]\n', '', out, flags=re.M))
