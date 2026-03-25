#!/usr/bin/env python3
"""
Command-line interface for the Touhou Unpack Tool.
"""

import os
import sys
import subprocess
import argparse
import shutil
from pathlib import Path
from . import extractors
from . import converters
from . import bfa_processor
from . import dialogue_processor


def clean_directory(dir_path: Path) -> None:
    """Clean directory contents but keep the directory and .gitignore."""
    if not dir_path.exists():
        return
    for item in dir_path.iterdir():
        if item.name == '.gitignore':
            continue
        if item.is_file():
            item.unlink()
        elif item.is_dir():
            shutil.rmtree(item)


def find_thtk_tools(thtk_dir: Path) -> dict:
    """Find thtk executable paths."""
    tools = {}
    for tool in ['thanm', 'thdat', 'thmsg', 'thecl']:
        tool_path = thtk_dir / tool
        if tool_path.exists():
            tools[tool] = str(tool_path)
        else:
            # Try with .exe extension on Windows
            tool_exe = tool_path.with_suffix('.exe')
            if tool_exe.exists():
                tools[tool] = str(tool_exe)
    return tools


def detect_game_version(game_dir: Path) -> tuple[str, bool]:
    """Detect TH version and trial status from exe files."""
    for exe_file in game_dir.glob('th*.exe'):
        filename = exe_file.stem  # Remove .exe
        core = filename[2:]  # Remove 'th' prefix

        is_trial = core.endswith('tr')
        if is_trial:
            verpart = core[:-2]
        else:
            verpart = core

        # Check if verpart is 2-3 digits
        if verpart.isdigit() and 2 <= len(verpart) <= 3:
            return verpart, is_trial

    raise ValueError(f"No valid TH exe found in {game_dir}")


def run_command(cmd: list[str], cwd: Path | None = None) -> None:
    """Run a command and check for errors."""
    try:
        subprocess.run(cmd, cwd=cwd, check=True, capture_output=True, text=True)
    except subprocess.CalledProcessError as e:
        print(f"Command failed: {' '.join(cmd)}")
        print(f"Return code: {e.returncode}")
        if e.stdout:
            print(f"Stdout: {e.stdout}")
        if e.stderr:
            print(f"Stderr: {e.stderr}")
        raise


def unpack_dat(thtk_dat: str, version: str, dat_file: Path, workspace: Path) -> None:
    """Unpack DAT file."""
    print("Unpacking DAT file...")
    cmd = [thtk_dat, '-x', version, str(dat_file), '-C', str(workspace)]
    run_command(cmd)


def unpack_anm(thtk_anm: str, version: str, workspace: Path, anm_dir: Path) -> None:
    """Unpack ANM files."""
    print("Unpacking ANM files...")
    anm_dir.mkdir(exist_ok=True)

    # Extract ANM files
    for anm_file in workspace.glob('*.anm'):
        cmd = [thtk_anm, '-x', version, str(anm_file), '-ouuv']
        run_command(cmd, cwd=anm_dir)

    # Generate anm.txt
    with open(anm_dir / 'anm.txt', 'w') as f:
        for anm_file in workspace.glob('*.anm'):
            cmd = [thtk_anm, '-l', version, '-ouv', '-m', 'anmmap', str(anm_file)]
            result = subprocess.run(cmd, capture_output=True, text=True, check=True)
            f.write(result.stdout)


def unpack_msg(thtk_msg: str, version: str, workspace: Path, msg_dir: Path) -> None:
    """Unpack MSG files."""
    print("Unpacking MSG files...")
    msg_dir.mkdir(exist_ok=True)

    # Unpack various MSG files
    patterns = ['pl*.msg', 'st*.msg', 'msg*.msg', 'msg*.dat']
    for pattern in patterns:
        for msg_file in workspace.glob(pattern):
            output_file = msg_dir / f"{msg_file.stem}.txt"
            cmd = [thtk_msg, '-d', version, str(msg_file), str(output_file)]
            try:
                run_command(cmd)
            except subprocess.CalledProcessError:
                print(f"Warning: failed to unpack {msg_file}, skipping.")

    # Unpack END MSG files
    for msg_file in workspace.glob('e*.msg'):
        output_file = msg_dir / f"{msg_file.stem}.txt"
        cmd = [thtk_msg, '-e', '-d', version, str(msg_file), str(output_file)]
        try:
            run_command(cmd)
        except subprocess.CalledProcessError:
            print(f"Warning: failed to unpack {msg_file}, skipping.")


def unpack_ecl(thtk_ecl: str, version: str, workspace: Path, ecl_dir: Path) -> None:
    """Unpack ECL files."""
    print("Unpacking ECL files...")
    ecl_dir.mkdir(exist_ok=True)

    for ecl_file in workspace.glob('*.ecl'):
        output_file = ecl_dir / f"{ecl_file.stem}.txt"
        cmd = [thtk_ecl, '-d', version, str(ecl_file), '-rxj', str(output_file)]
        try:
            run_command(cmd)
        except subprocess.CalledProcessError:
            print(f"Warning: failed to unpack {ecl_file}, skipping.")


def convert_encoding(script_dir: Path) -> None:
    """Convert encoding to UTF-8."""
    print("Converting encoding to UTF-8...")
    converters.convert_shift_jis_to_utf8(script_dir)


def process_dialogue(script_dir: Path, version: str) -> None:
    """Process dialogue files."""
    print("Processing dialogue files...")
    msg_dir = script_dir / 'msg'
    dialogue_dir = script_dir / 'dialogue'
    dialogue_processor.process_dialogue_files(version, msg_dir, dialogue_dir)


def unpack_bgm(script_dir: Path, workspace: Path, game_dir: Path, bgm_dir: Path, version: str, is_trial: bool, mp3: bool = False, fade: float = 3.0) -> None:
    """Unpack BGM files and generate BgmForAll."""
    print("Unpacking BGM files...")
    bgm_dir.mkdir(exist_ok=True)

    bgm_dat = f"thbgm{'_tr' if is_trial else ''}.dat"
    bgm_fmt = f"thbgm{'_tr' if is_trial else ''}.fmt"

    bgm_dat_path = game_dir / bgm_dat
    bgm_fmt_path = workspace / bgm_fmt

    if not bgm_dat_path.exists():
        print(f"Warning: {bgm_dat_path} not found, skipping BGM unpack")
        return

    if not bgm_fmt_path.exists():
        print(f"Warning: {bgm_fmt_path} not found, skipping BGM unpack")
        return

    # Determine musiccmt file path
    music_cmt = workspace / f"musiccmt{'_tr' if is_trial else ''}.txt"

    # Change to bgm directory and run extractors
    original_cwd = Path.cwd()
    try:
        os.chdir(bgm_dir)
        # Simulate command line arguments for extractors
        original_argv = sys.argv
        sys.argv = ['extractors', '-f', str(bgm_fmt_path), '-d', str(bgm_dat_path), '-lWI', '-L', '2', '--fade', str(fade)]
        if mp3:
            sys.argv.append('-M')
        extractors.main()
        sys.argv = original_argv
    finally:
        os.chdir(original_cwd)

    # Generate BgmForAll info
    if music_cmt.exists():
        bfa_processor.process_bgm_metadata(str(music_cmt), str(bgm_dir))


def main():
    parser = argparse.ArgumentParser(description="Touhou Game Unpack Tool")
    parser.add_argument('game_dir', nargs='?', help='Path to the Touhou game directory')
    parser.add_argument('--skip-dat', action='store_true', help='Skip DAT unpacking')
    parser.add_argument('--skip-anm', action='store_true', help='Skip ANM unpacking')
    parser.add_argument('--skip-msg', action='store_true', help='Skip MSG unpacking')
    parser.add_argument('--skip-ecl', action='store_true', help='Skip ECL unpacking')
    parser.add_argument('--skip-encoding', action='store_true', help='Skip encoding conversion')
    parser.add_argument('--skip-bgm', action='store_true', help='Skip BGM unpacking')
    parser.add_argument('--skip-dialogue', action='store_true', help='Skip dialogue processing')
    parser.add_argument('--mp3', action='store_true', help='同时将 WAV 转为 MP3 (需要 ffmpeg)')
    parser.add_argument('--fade', type=float, default=3.0, metavar='', help='淡出时长（秒），默认3.0')
    parser.add_argument('--clean', action='store_true', help='Clean all output directories before unpacking')
    parser.add_argument('--no-clean', action='store_true', help='Do not clean output directories (default is to clean)')

    args = parser.parse_args()

    script_dir = Path(__file__).parent.parent.parent  # Adjust path to project root

    if args.game_dir is None:
        if args.clean:
            # Clean output directories only
            for dir_name in ['anm', 'bgm', 'data', 'dialogue', 'ecl', 'msg']:
                dir_path = script_dir / dir_name
                clean_directory(dir_path)
            print("Output directories cleaned.")
            return
        else:
            parser.error("game_dir is required unless --clean is specified")

    game_dir = Path(args.game_dir).resolve()

    # Clean output directories (default behavior, unless --no-clean is specified)
    if not args.no_clean:
        for dir_name in ['anm', 'bgm', 'data', 'dialogue', 'ecl', 'msg']:
            dir_path = script_dir / dir_name
            clean_directory(dir_path)
    elif args.clean:
        # If --clean is explicitly specified, clean even if --no-clean is also specified (clean takes precedence)
        for dir_name in ['anm', 'bgm', 'data', 'dialogue', 'ecl', 'msg']:
            dir_path = script_dir / dir_name
            clean_directory(dir_path)

    # Ensure workspace exists
    workspace = script_dir / 'data'
    workspace.mkdir(exist_ok=True)

    # Find thtk tools
    thtk_dir = script_dir / 'thtk'
    tools = find_thtk_tools(thtk_dir)
    if not tools:
        raise RuntimeError("thtk tools not found in thtk/ directory")

    # Detect game version
    version, is_trial = detect_game_version(game_dir)
    print(f"Detected TH{version}{' trial' if is_trial else ''}")

    # Determine file names
    dat_file = game_dir / f"th{version}{'tr' if is_trial else ''}.dat"

    # Unpack steps
    if not args.skip_dat and dat_file.exists():
        unpack_dat(tools['thdat'], version, dat_file, workspace)

    if not args.skip_anm:
        unpack_anm(tools['thanm'], version, workspace, script_dir / 'anm')

    if not args.skip_msg:
        unpack_msg(tools['thmsg'], version, workspace, script_dir / 'msg')

    if not args.skip_ecl:
        unpack_ecl(tools['thecl'], version, workspace, script_dir / 'ecl')

    if not args.skip_encoding:
        convert_encoding(script_dir)

    if not args.skip_dialogue:
        process_dialogue(script_dir, version)

    if not args.skip_bgm:
        unpack_bgm(script_dir, workspace, game_dir, script_dir / 'bgm', version, is_trial, args.mp3, args.fade)

    print("Unpacking completed!")


if __name__ == '__main__':
    main()