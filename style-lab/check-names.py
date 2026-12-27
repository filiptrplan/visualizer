"""Reports models that are defined in more than one place: the last one silently wins, in every world."""
import re, collections, pathlib
here = pathlib.Path(__file__).parent
page = (here / 'world.html').read_text()
files = re.findall(r'<script src="([^"]+)"', page)
places = collections.defaultdict(list)
for f in files + ['world.html']:
    text = (here / f).read_text()
    for m in re.finditer(r"(?:build|sprite)\('(\w+)'\s*,|\bmeshes\.(\w+)\s*=(?!=)", text):
        places[m[1] or m[2]].append(f"{f}:{text.count(chr(10), 0, m.start()) + 1}")
twice = {k: v for k, v in places.items() if len(v) > 1}
print(len(files), 'files,', len(places), 'models,', len(twice), 'defined twice')
for k, v in twice.items(): print(' ', k, *v)

# A const declared at the top level of two scripts stops the second script from loading at all.
top = collections.defaultdict(set)
for f in files + ['world.html']:
    for m in re.finditer(r"^(?:const|let|class|function)\s+(\w+)|^\}?;?const\s+(\w+)", (here / f).read_text(), re.M):
        top[m[1] or m[2]].add(f)
for k, v in top.items():
    if len(v) > 1: print('  declared in several files:', k, *sorted(v)); twice[k] = v
raise SystemExit(bool(twice))
