#!/usr/bin/env python3
"""Equivalent to cspuz_core/util/emcc_wrapper, preserving Rust's callback exports."""
import argparse
import json
import os
import subprocess

parser = argparse.ArgumentParser()
parser.add_argument('-o', required=True)
args, rest = parser.parse_known_args()
root, ext = os.path.splitext(args.o)
assert ext in ('.js', '.wasm')
rest = [v for v in rest if v != '-sSIDE_MODULE=2']
if os.path.basename(root) in ('cspuz_solver_backend', 'dfs_solver'):
    exports = {'_solve_problem', '_enumerate_answers_problem', '_malloc', '_free',
               '_numlin_cubes', '_numlin_solve_cube', '_numlin_split_cube', '_numlin_estimate_cube',
               '_numlin_coop'}
    if os.path.basename(root) == 'dfs_solver':
        exports = {'_dfs_solve', '_dfs_prepare', '_malloc', '_free'}
    cleaned = []
    for value in rest:
        if value.startswith('EXPORTED_FUNCTIONS='):
            raw = value.split('=', 1)[1]
            exports.update(json.loads(raw) if raw.startswith('[') else raw.split(','))
            if cleaned and cleaned[-1] == '-s': cleaned.pop()
        else:
            cleaned.append(value)
    rest = cleaned + ['-s', 'EXPORTED_FUNCTIONS=' + ','.join(sorted(exports))]
subprocess.check_call(['emcc', '-o', root + '.js', *rest])
