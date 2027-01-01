# unityfs-cli

A CLI tool to export Unity assets. It uses the same export code as [unspiv](https://github.com/lmmtrr/unspiv), so the output matches the app's **Export All Shown Items**.

## Output

Give it a file or a folder. Files that depend on each other are found automatically, so pass the whole folder when a model is split across several bundles.

| Folder                            | Contents                                                                                       |
| --------------------------------- | ---------------------------------------------------------------------------------------------- |
| `live2d`, `spine`                 | One folder per model, ready to open                                                            |
| `model3d`                         | One GLB per 3D model, with its textures inside. Animations are not included.                   |
| `ugui`                            | Sprites of Unity UI layouts                                                                    |
| `image`, `sprite`                 | PNG (or EXR for HDR textures with `--hdr`). Textures used by 3D models are only in the GLB.     |
| `audio`, `video`, `text`, `shader` and others | Other assets, grouped by kind                                                      |

When a folder contains 3D characters, other 3D models such as props and backgrounds are skipped, as in unspiv.

## Usage

```bash
unityfs-cli <PATH>...
```

Run it without a path to start the interactive mode, where you can drag and drop files or folders onto the terminal.

| Option                  | Description                                                                                                  |
| ----------------------- | ------------------------------------------------------------------------------------------------------------ |
| `-o`, `--output <DIR>`  | Output folder (default: `./out`)                                                                             |
| `-n`, `--name <NAME>`   | Export only items whose name contains this text                                                              |
| `-t`, `--type <TYPE>`   | Export only items whose kind or Unity class contains this text, such as `live2d`, `image`, or `texture2d`    |
| `--hdr`                 | Save HDR textures as EXR                                                                                     |
| `--no-maps`             | Leave normal, occlusion, emission, and metallic maps out of GLB files                                        |
| `-m`, `--metadata`      | Also dump GameObjects, Transforms, Materials, MonoBehaviours, and AnimationClips as JSON into `metadata`      |
| `-b`, `--by-file`       | Extract every asset of each bundle into a folder named after it, without assembling models                   |

### Examples

```bash
# Export everything in a folder:
unityfs-cli path/to/folder

# Export only Live2D models:
unityfs-cli -t live2d path/to/folder

# Export only images with "character" in their name:
unityfs-cli -t image -n character path/to/folder
```

## License

[MIT License](LICENSE)
