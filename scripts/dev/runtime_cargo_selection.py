"""Choose a real Cargo runtime target while preserving its qualified workspace graph."""
from pathlib import Path


def command(manifest, runtime_package, runtime_bin, keeper_package, keeper_feature):
    # Keep the workspace package in feature resolution, while --bin filters its
    # own targets. This avoids selecting a second transitive macro/build graph.
    return ['cargo', 'build', '--manifest-path', str(manifest), '-p', runtime_package,
            '-p', keeper_package, '--features', keeper_package + '/' + keeper_feature,
            '--bin', runtime_bin, '--profile', 'dev', '--locked', '--offline',
            '--message-format=json-render-diagnostics']


def outputs(messages, target_root):
    root = Path(target_root).resolve()
    files, directories = set(), set()
    for message in messages:
        if message.get('reason') == 'compiler-artifact':
            paths, directory = message['filenames'], False
        elif message.get('reason') == 'build-script-executed':
            paths, directory = [message['out_dir']], True
        else:
            continue
        for raw in paths:
            path = Path(raw)
            if not path.is_absolute() or not path.is_relative_to(root) or path.resolve() != path:
                raise ValueError('Cargo output escapes its canonical target root')
            path.stat()  # A fresh flag or rmeta is not an rlib.
            if (directory and not path.is_dir()) or (not directory and not path.is_file()):
                raise ValueError('Unexpected Cargo output type')
            (directories if directory else files).add(str(path))
    return {'files': sorted(files), 'build_output_dirs': sorted(directories)}
