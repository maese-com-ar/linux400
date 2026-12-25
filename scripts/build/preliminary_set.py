#!/usr/bin/env python3
"""Emit finite artifact-only recipes from fixed own inputs. Never run commands,
load images, infer Approval, change a catalog, install or start a runtime.
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

LOCK = Path(__file__).with_name('preliminary') / 'sources.lock.json'


def digest(path):
    if path.is_symlink() or not path.is_file():
        raise ValueError(f'Expected regular non-symlink input: {path}')
    return hashlib.sha256(path.read_bytes()).hexdigest()


def validate_inputs(repo, lock):
    if lock.get('lock_version') != 1 or lock.get('native_abi') != 3:
        raise ValueError('Unsupported preliminary lock/ABI')
    revision = lock['source_revision']
    actual_tree = subprocess.check_output(['git', 'rev-parse', revision + '^{tree}'], cwd=repo, text=True).strip()
    if actual_tree != lock['full_source_tree']:
        raise ValueError('Fixed source tree mismatch')
    for name, expected in lock['checked_inputs'].items():
        parts = Path(name).parts
        if Path(name).is_absolute() or '..' in parts:
            raise ValueError('Relative fixed source path required')
        if digest(repo / name) != expected:
            raise ValueError(f'Changed/missing fixed input: {name}')
        original = subprocess.check_output(['git', 'show', revision + ':' + name], cwd=repo)
        if hashlib.sha256(original).hexdigest() != expected:
            raise ValueError(f'Source lock differs from fixed Git object: {name}')


def recipes(repo, output, tools, lock):
    """Fingerprints are identity evidence only. No review/admission bit is accepted."""
    validate_inputs(repo, lock)
    if not output.is_absolute() or output.is_symlink() or output.exists():
        raise ValueError('New absolute output directory required; planner never creates it')
    if set(tools) != {'srv400c', 'rustc', 'cobc', 'frontend'}:
        raise ValueError('Exact existing tools/frontend required')
    identities = {name: {'path': str(path), 'sha256': digest(path)} for name, path in tools.items()}
    native = ['--rustc', str(tools['rustc']), '--frontend-rlib', str(tools['frontend']),
              '--frontend-dependencies', str(tools['frontend'].parent),
              '--frontend-sha256', identities['frontend']['sha256']]
    steps = []
    for language, source in lock['languages'].items():
        config = repo / 'scripts/test/fixtures/resource_cli' / (language + '.json')
        value = json.loads(config.read_text())
        if (value['language'] != language or value['descriptor']['descriptor_version'] != 3
                or value['descriptor']['abi'] != lock['abi']
                or value['profile']['profile_version'] != 2
                or value['profile']['context'] != lock['context']):
            raise ValueError('Language/ABI/profile mismatch')
        package, image = output / (language + '.pkg'), output / (language + '.image')
        prefix = [str(tools['srv400c']), 'resources']
        compile_tools = native if language == 'rpg' else (['--cobc', str(tools['cobc'])] if language == 'cobol' else [])
        commands = [
            prefix + ['check-config', '--config', str(config)],
            prefix + ['compile', '--input', str(repo / source), '--config', str(config), '--output', str(package), *compile_tools],
            prefix + ['inspect', '--input', str(package), '--config', str(config)],
            prefix + ['build-image', '--input', str(package), '--config', str(config), '--output', str(image), *(native if language == 'rpg' else [])],
            prefix + ['inspect-image', '--input', str(image), '--config', str(config)],
        ]
        steps.append({'language': language, 'commands': commands,
                      'config_sha256': digest(config), 'source_sha256': digest(repo / source),
                      'pins': value['profile']['imports'], 'resources': value['requirements'],
                      'construction_only': True, 'deployment_config': False})
    return {'recipe_version': 1, 'source_revision': lock['source_revision'],
            'full_source_tree': lock['full_source_tree'], 'target': lock['target'],
            'tools': identities, 'steps': steps, 'commands_executed': False,
            'native_review_issued': False, 'administratively_admitted': False,
            'runtime_activated': False, 'deployment_ready': False,
            'lanes_are_separate_fixtures': True,
            'planned_namespaces': {'c': 'PRELC', 'rpg': 'PRELRPG', 'cobol': 'PRELCBL'},
            'namespace_creation_authorized': False,
            'pending': ['Replace synthetic object IDs/a-b pins via real own STEP/DSPF catalog and exact artifacts',
                        'Concrete non-test trusted STEP/embedding and per-build native/runtime closure review',
                        'Separate namespace/object IDs for language lanes: their current APP/STEP contracts differ',
                        'Explicit administrative admission with existing authorities',
                        'Db2 SDK/driver/platform and installed acceptance remain separate'],
            'limits': 'Construction recipes for existing fixture subset; hash/inspection never emits Approval. No reproducible-byte claim across toolchains.'}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--repo', type=Path, default=Path(__file__).resolve().parents[2])
    parser.add_argument('--output-directory', required=True, type=Path)
    for name in ['srv400c', 'rustc', 'cobc', 'frontend']:
        parser.add_argument('--' + name, required=True, type=Path)
    args = parser.parse_args()
    try:
        report = recipes(args.repo.resolve(strict=True), args.output_directory,
                         {n: getattr(args, n).absolute() for n in ['srv400c', 'rustc', 'cobc', 'frontend']},
                         json.loads(LOCK.read_text()))
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as error:
        parser.exit(2, f'preliminary-set: {error}\n')
    print(json.dumps(report, indent=2))


if __name__ == '__main__':
    main()
