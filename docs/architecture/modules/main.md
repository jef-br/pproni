# main

[Up: module pages](TOC-module-architecture.md)

Starts the `app` modules: [2. Modules: `app`](../02-modules-app.md)

## main.rs

### Command line
* **No arguments** (or any count other than two or three)**:** the desktop flow.
  * Watches `PPRONI-INPUT`
  * Writes to `PPRONI-OUTPUT`
  * Moves the originals of processed images to `PPRONI-BACKUP`

* **`<input_dir> <output_dir> [backup_dir]`:** a plain batch, for development and testing only.
  Without the third argument the backup folder is `PPRONI-BACKUP` beside the output folder.
* **`--enable-headcuts`**, anywhere in the arguments, turns headcutting on for a batch run. The
  desktop flow ignores it; it asks instead, and for now only when `PERMIT_HEADCUTS` is true.
