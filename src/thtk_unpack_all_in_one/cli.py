"""
Command-line interface for the Touhou Unpack Tool.
"""

import argparse
import sys


def main():
    """Main CLI entry point."""
    parser = argparse.ArgumentParser(
        description="Touhou Game Unpack Tool - Extract game assets"
    )
    parser.add_argument(
        'game_dir',
        help='Path to the Touhou game directory containing thXX.exe'
    )
    parser.add_argument(
        '--skip-dat', action='store_true',
        help='Skip DAT file unpacking'
    )
    parser.add_argument(
        '--skip-anm', action='store_true',
        help='Skip ANM file unpacking'
    )
    parser.add_argument(
        '--skip-msg', action='store_true',
        help='Skip MSG file unpacking'
    )
    parser.add_argument(
        '--skip-ecl', action='store_true',
        help='Skip ECL file unpacking'
    )
    parser.add_argument(
        '--skip-encoding', action='store_true',
        help='Skip encoding conversion to UTF-8'
    )
    parser.add_argument(
        '--skip-bgm', action='store_true',
        help='Skip BGM unpacking and processing'
    )

    parser.parse_args()  # Parse but don't use yet

    print("CLI integration pending. Use unpack.py directly.")
    sys.exit(1)


if __name__ == '__main__':
    main()