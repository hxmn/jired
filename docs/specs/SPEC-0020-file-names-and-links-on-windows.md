# SPEC-0020: File names and links on Windows and other platforms
Scope: file system behaviour that `src/project` depends on.

## Names
- Windows silently strips trailing dots and spaces from a file name. The name jired writes would then differ from the one it looks for. `naming::sanitize` removes them on every platform.

## Links
- Windows needs to know whether a symlink's target is a file or a directory. `links::symlink` uses the file form, since it links issue files.
- Windows refuses to create a symlink without Developer Mode or elevation. The caller falls back to another kind of link.
- A broken symlink does not "exist" for an ordinary existence check. `links::remove` must still remove it, or it would stay for good.
