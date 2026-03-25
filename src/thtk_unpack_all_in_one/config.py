"""
Configuration management for the Touhou Unpack Tool.
"""

import tomllib
from pathlib import Path
from typing import Dict, Any, Optional


class Config:
    """Configuration manager."""

    def __init__(self, config_file: Optional[Path] = None):
        self.config_file = config_file or Path('unpack_config.toml')
        self._config: Dict[str, Any] = self._load_defaults()

        if self.config_file.exists():
            self._load_from_file()

    def _load_defaults(self) -> Dict[str, Any]:
        """Load default configuration."""
        return {
            'general': {
                'workspace': 'data',
                'output_dirs': {
                    'anm': 'anm',
                    'msg': 'msg',
                    'ecl': 'ecl',
                    'bgm': 'bgm',
                    'dialogue': 'dialogue'
                }
            },
            'thtk': {
                'path': 'thtk'
            },
            'processing': {
                'skip_dat': False,
                'skip_anm': False,
                'skip_msg': False,
                'skip_ecl': False,
                'skip_encoding': False,
                'skip_bgm': False,
                'bgm_loop_count': 2
            },
            'game_versions': {
                '6': {'name': '红魔乡', 'trial_suffix': 'tr'},
                '7': {'name': '妖妖梦', 'trial_suffix': 'tr'},
                '8': {'name': '永夜抄', 'trial_suffix': 'tr'},
                '9': {'name': '花映塚', 'trial_suffix': 'tr'},
                '10': {'name': '风神录', 'trial_suffix': 'tr'},
                '11': {'name': '地灵殿', 'trial_suffix': 'tr'},
                '12': {'name': '星莲船', 'trial_suffix': 'tr'},
                '13': {'name': '神灵庙', 'trial_suffix': 'tr'},
                '14': {'name': '辉针城', 'trial_suffix': 'tr'},
                '15': {'name': '绀珠传', 'trial_suffix': 'tr'},
                '16': {'name': '天空璋', 'trial_suffix': 'tr'},
                '17': {'name': '鬼形兽', 'trial_suffix': 'tr'},
                '18': {'name': '虹龙洞', 'trial_suffix': 'tr'},
                '19': {'name': '兽王园', 'trial_suffix': 'tr'},
                '20': {'name': '锦上京', 'trial_suffix': 'tr'}
            }
        }

    def _load_from_file(self) -> None:
        """Load configuration from TOML file."""
        try:
            with open(self.config_file, 'rb') as f:
                file_config = tomllib.load(f)
            self._merge_config(self._config, file_config)
        except Exception as e:
            print(f"Warning: Failed to load config file {self.config_file}: {e}")

    def _merge_config(self, base: Dict[str, Any], update: Dict[str, Any]) -> None:
        """Recursively merge update into base."""
        for key, value in update.items():
            if isinstance(value, dict) and key in base and isinstance(base[key], dict):
                self._merge_config(base[key], value)
            else:
                base[key] = value

    def get(self, key: str, default=None):
        """Get configuration value by dot-separated key."""
        keys = key.split('.')
        value = self._config
        try:
            for k in keys:
                value = value[k]
            return value
        except KeyError:
            return default

    def set(self, key: str, value: Any) -> None:
        """Set configuration value by dot-separated key."""
        keys = key.split('.')
        config = self._config
        for k in keys[:-1]:
            config = config.setdefault(k, {})
        config[keys[-1]] = value

    def save(self) -> None:
        """Save configuration to file."""
        # Simple TOML-like output (could use tomli_w for proper TOML)
        with open(self.config_file, 'w', encoding='utf-8') as f:
            f.write("# Touhou Unpack Tool Configuration\n\n")
            self._write_config(f, self._config)

    def _write_config(self, f, config: Dict[str, Any], prefix: str = "") -> None:
        """Write configuration dictionary to file."""
        for key, value in config.items():
            full_key = f"{prefix}.{key}" if prefix else key
            if isinstance(value, dict):
                f.write(f"[{full_key}]\n")
                for sub_key, sub_value in value.items():
                    if isinstance(sub_value, dict):
                        self._write_config(f, {sub_key: sub_value}, full_key)
                    else:
                        f.write(f'{sub_key} = "{sub_value}"\n' if isinstance(sub_value, str) else f"{sub_key} = {sub_value}\n")
                f.write("\n")
            else:
                f.write(f'{full_key} = "{value}"\n' if isinstance(value, str) else f"{full_key} = {value}\n")


# Global config instance
config = Config()