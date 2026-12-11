//! Shell completion scripts for `deepfield completion`. They ask `deepfield` itself for the
//! commands, scenes, keys, presets and events, so they stay current as those change.
//!
//! Windows adds PowerShell, its own shell; its bash, zsh and fish (Git Bash, MSYS2, WSL) also
//! complete `deepfield.exe` and strip the carriage returns a Windows program ends lines with.

use super::{Output, Platform};

pub fn usage(p: Platform) -> String {
    match p {
        Platform::Mac | Platform::Linux => "\
deepfield completion zsh|bash|fish

  zsh:  deepfield completion zsh > ~/.zfunc/_deepfield   (with ~/.zfunc on fpath)
  bash: deepfield completion bash > ~/.local/share/bash-completion/completions/deepfield
  fish: deepfield completion fish > ~/.config/fish/completions/deepfield.fish",
        Platform::Windows => "\
deepfield completion powershell|bash|zsh|fish

  PowerShell: deepfield completion powershell >> $PROFILE   (then open a new terminal)
  bash:       deepfield completion bash > ~/.local/share/bash-completion/completions/deepfield
  zsh:        deepfield completion zsh > ~/.zfunc/_deepfield   (with ~/.zfunc on fpath)
  fish:       deepfield completion fish > ~/.config/fish/completions/deepfield.fish",
    }
    .to_string()
}

fn shells(p: Platform) -> &'static [&'static str] {
    match p {
        Platform::Mac | Platform::Linux => &["zsh", "bash", "fish"],
        Platform::Windows => &["powershell", "bash", "zsh", "fish"],
    }
}

/// `deepfield completion SHELL`.
pub fn run(args: &[String], p: Platform) -> Output {
    let mut o = Output::default();
    let list = shells(p);
    match args.first() {
        None => o.fail(&format!("usage: deepfield completion {}", list.join("|"))),
        Some(shell) => match script(shell, p) {
            Some(s) => o.print(&s),
            None => o.fail(&format!("no completion for {shell} ({})", list.join(", "))),
        },
    }
    o
}

/// The script for `shell` (any case; `pwsh` is PowerShell), without a final newline.
pub fn script(shell: &str, p: Platform) -> Option<String> {
    let win = p == Platform::Windows;
    let shell = match shell.to_lowercase().as_str() {
        "pwsh" => "powershell".to_string(),
        s => s.to_string(),
    };
    if !shells(p).contains(&shell.as_str()) {
        return None;
    }
    let completion = shells(p).join(" ");
    let codecs = if p == Platform::Mac { "h264 hevc prores" } else { "h264 hevc" };
    let text = match shell.as_str() {
        "powershell" => return Some(POWERSHELL.trim().to_string()),
        "zsh" => ZSH
            .replace("{names}", if win { "deepfield deepfield.exe" } else { "deepfield" })
            .replace("{help}", if p != Platform::Mac { "dev " } else { "" })
            .replace("2>/dev/null", if win { "2>/dev/null | tr -d '\\r'" } else { "2>/dev/null" }),
        "bash" => BASH
            .replace("{names}", if win { "deepfield deepfield.exe" } else { "deepfield" })
            .replace("2>/dev/null", if win { "2>/dev/null | tr -d '\\r'" } else { "2>/dev/null" }),
        _ => FISH.replace("2>/dev/null", if win { "2>/dev/null | string trim -r -c \\r" } else { "2>/dev/null" }),
    };
    Some(text.replace("{completion}", &completion).replace("{codecs}", codecs).trim().to_string())
}

const ZSH: &str = r#"
#compdef {names}

_deepfield() {
  local -a cmds
  if (( CURRENT == 2 )); then
    cmds=(${(f)"$(deepfield help --commands 2>/dev/null)"})
    _describe 'command' cmds
    return
  fi
  local cmd=$words[2]
  case $cmd in
    scene)
      if (( CURRENT == 3 )); then
        compadd -- random ${(f)"$(deepfield scenes --names 2>/dev/null)"}
      else
        compadd -S '=' -- ${(f)"$(deepfield keys --all --names 2>/dev/null)"}
      fi ;;
    set)
      compadd -S '=' -- ${(f)"$(deepfield keys --all --names 2>/dev/null)"} ;;
    get|reset)
      compadd -- ${(f)"$(deepfield keys --all --names 2>/dev/null)"} ;;
    keys|presets)
      [[ $words[CURRENT-1] == --scene ]] && compadd -- ${(f)"$(deepfield scenes --names 2>/dev/null)"} ;;
    preset)
      if (( CURRENT == 3 )); then
        compadd -- apply save delete rename export import
      elif [[ $words[3] == (import|export) ]]; then
        _files
      else
        compadd -- ${(f)"$(deepfield presets --names 2>/dev/null)"}
        _files -g '*.deepfield'
      fi ;;
    event)
      compadd -- ${(f)"$(deepfield events --all --names 2>/dev/null)"} ;;
    schedule) compadd -- status on off next ;;
    login) compadd -- status on off ;;
    completion) compadd -- {completion} ;;
    help) compadd -- {help}${${(f)"$(deepfield help --commands 2>/dev/null)"}%%:*} ;;
    customize) compadd -- --section scene sky image system phone schedule ;;
    logs) compadd -- --verbose --follow --path --with-settings ;;
    render)
      case $words[CURRENT-1] in
        --scene) compadd -- ${(f)"$(deepfield scenes --names 2>/dev/null)"} ;;
        --preset) compadd -- ${(f)"$(deepfield presets --names 2>/dev/null)"}; _files -g '*.deepfield' ;;
        --codec) compadd -- {codecs} ;;
        *)
          if [[ $PREFIX == -* ]]; then
            compadd -- --scene --preset --defaults --config --smooth --no-events --demo --size --scale \
              --time --duration --fps --speed --loop --codec --bitrate --open --quiet
          else
            compadd -- image video timelapse
            _files
          fi ;;
      esac ;;
  esac
}

compdef _deepfield {names}
"#;

const BASH: &str = r#"
_deepfield() {
  local cur=${COMP_WORDS[COMP_CWORD]} prev=${COMP_WORDS[COMP_CWORD-1]}
  if (( COMP_CWORD == 1 )); then
    COMPREPLY=($(compgen -W "$(deepfield help --commands 2>/dev/null | cut -d: -f1)" -- "$cur"))
    return
  fi
  case $prev in
    --scene) COMPREPLY=($(compgen -W "$(deepfield scenes --names 2>/dev/null)" -- "$cur")); return ;;
    --codec) COMPREPLY=($(compgen -W "{codecs}" -- "$cur")); return ;;
    --section) COMPREPLY=($(compgen -W "scene sky image system phone schedule" -- "$cur")); return ;;
  esac
  case ${COMP_WORDS[1]} in
    scene)
      if (( COMP_CWORD == 2 )); then
        COMPREPLY=($(compgen -W "random $(deepfield scenes --names 2>/dev/null)" -- "$cur"))
      else
        compopt -o nospace; COMPREPLY=($(compgen -S = -W "$(deepfield keys --all --names 2>/dev/null)" -- "$cur"))
      fi ;;
    set) compopt -o nospace; COMPREPLY=($(compgen -S = -W "$(deepfield keys --all --names 2>/dev/null)" -- "$cur")) ;;
    get|reset) COMPREPLY=($(compgen -W "$(deepfield keys --all --names 2>/dev/null)" -- "$cur")) ;;
    preset)
      if (( COMP_CWORD == 2 )); then COMPREPLY=($(compgen -W "apply save delete rename export import" -- "$cur"))
      else COMPREPLY=($(compgen -f -- "$cur")); fi ;;
    event) COMPREPLY=($(compgen -W "$(deepfield events --all --names 2>/dev/null)" -- "$cur")) ;;
    schedule) COMPREPLY=($(compgen -W "status on off next" -- "$cur")) ;;
    login) COMPREPLY=($(compgen -W "status on off" -- "$cur")) ;;
    completion) COMPREPLY=($(compgen -W "{completion}" -- "$cur")) ;;
    customize) COMPREPLY=($(compgen -W "--section" -- "$cur")) ;;
    logs) COMPREPLY=($(compgen -W "--verbose --follow --path --with-settings" -- "$cur")) ;;
    render)
      if [[ $cur == -* ]]; then
        COMPREPLY=($(compgen -W "--scene --preset --defaults --config --smooth --no-events --demo --size --scale --time --duration --fps --speed --loop --codec --bitrate --open --quiet" -- "$cur"))
      else
        COMPREPLY=($(compgen -W "image video timelapse" -- "$cur") $(compgen -f -- "$cur"))
      fi ;;
  esac
}
complete -F _deepfield {names}
"#;

const FISH: &str = r#"
function __deepfield_cmds; deepfield help --commands 2>/dev/null | string replace ':' \t; end
complete -c deepfield -f
complete -c deepfield -n __fish_use_subcommand -a '(__deepfield_cmds)'
complete -c deepfield -n '__fish_seen_subcommand_from scene' -a 'random (deepfield scenes --names 2>/dev/null)'
complete -c deepfield -n '__fish_seen_subcommand_from get reset' -a '(deepfield keys --all --names 2>/dev/null)'
complete -c deepfield -n '__fish_seen_subcommand_from set' -a '(deepfield keys --all --names 2>/dev/null | string replace -r \'$\' =)'
complete -c deepfield -n '__fish_seen_subcommand_from preset' -a 'apply save delete rename export import (deepfield presets --names 2>/dev/null)'
complete -c deepfield -n '__fish_seen_subcommand_from event' -a '(deepfield events --all --names 2>/dev/null)'
complete -c deepfield -n '__fish_seen_subcommand_from schedule' -a 'status on off next'
complete -c deepfield -n '__fish_seen_subcommand_from login' -a 'status on off'
complete -c deepfield -n '__fish_seen_subcommand_from completion' -a '{completion}'
complete -c deepfield -n '__fish_seen_subcommand_from customize' -l section -x -a 'scene sky image system phone schedule'
complete -c deepfield -n '__fish_seen_subcommand_from logs' -l verbose -l follow -l path -l with-settings
complete -c deepfield -n '__fish_seen_subcommand_from render' -F -a 'image video timelapse'
complete -c deepfield -n '__fish_seen_subcommand_from render keys presets' -l scene -x -a '(deepfield scenes --names 2>/dev/null)'
"#;

const POWERSHELL: &str = r#"
# Deep Field: tab completion for `deepfield`
Register-ArgumentCompleter -Native -CommandName deepfield, deepfield.exe -ScriptBlock {
    param($wordToComplete, $commandAst, $cursorPosition)
    $words = @($commandAst.CommandElements | ForEach-Object { $_.ToString() })
    # the word being completed, when the cursor is past the last one, is a new empty word
    if ($wordToComplete -eq '') { $words += '' }
    $index = $words.Count - 1
    $prev = if ($index -ge 1) { $words[$index - 1] } else { '' }
    $ask = { param($a) & deepfield @a 2>$null }
    $candidates = @()
    $suffix = ''
    if ($index -eq 1) {
        $candidates = & $ask @('help', '--commands') | ForEach-Object { ($_ -split ':', 2)[0] }
    } elseif ($prev -eq '--scene') {
        $candidates = & $ask @('scenes', '--names')
    } elseif ($prev -eq '--preset') {
        $candidates = & $ask @('presets', '--names')
    } elseif ($prev -eq '--codec') {
        $candidates = 'h264', 'hevc'
    } elseif ($prev -eq '--section') {
        $candidates = 'scene', 'sky', 'image', 'system', 'phone', 'schedule'
    } elseif ($prev -eq '--style') {
        $candidates = 'dissolve', 'crossfade', 'pan', 'driftAway', 'warp', 'blackHole', 'random'
    } else {
        switch ($words[1]) {
            'scene' {
                if ($index -eq 2) { $candidates = @('random') + @(& $ask @('scenes', '--names')) }
                else { $candidates = & $ask @('keys', '--all', '--names'); $suffix = '=' }
            }
            'set' { $candidates = & $ask @('keys', '--all', '--names'); $suffix = '=' }
            { $_ -in 'get', 'reset' } { $candidates = & $ask @('keys', '--all', '--names') }
            'preset' {
                if ($index -eq 2) { $candidates = 'apply', 'save', 'delete', 'rename', 'export', 'import' }
                elseif ($words[2] -notin 'import', 'export') { $candidates = & $ask @('presets', '--names') }
            }
            'event' { $candidates = & $ask @('events', '--all', '--names') }
            'schedule' { $candidates = 'status', 'on', 'off', 'next' }
            'login' { $candidates = 'status', 'on', 'off' }
            'completion' { $candidates = 'powershell', 'bash', 'zsh', 'fish' }
            'help' { $candidates = @(& $ask @('help', '--commands') | ForEach-Object { ($_ -split ':', 2)[0] }) + 'dev' }
            'customize' { $candidates = '--section' }
            'logs' { $candidates = '--verbose', '--follow', '--path', '--with-settings' }
            'render' {
                if ($wordToComplete -like '-*') {
                    $candidates = '--scene', '--preset', '--defaults', '--config', '--smooth', '--no-events', '--demo',
                        '--size', '--scale', '--time', '--duration', '--fps', '--speed', '--loop', '--codec', '--bitrate',
                        '--open', '--quiet'
                } elseif ($index -eq 2) { $candidates = 'image', 'video', 'timelapse' }
            }
        }
    }
    @($candidates) | Where-Object { $_ -and $_ -like "$wordToComplete*" } | ForEach-Object {
        $text = "$_$suffix"
        # names with spaces (preset names) need quotes
        if ($text -match '\s') { $text = "'$text'" }
        [System.Management.Automation.CompletionResult]::new($text, $_, 'ParameterValue', $_)
    }
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shell_on_each_platform() {
        for (p, list) in [(Platform::Mac, &["zsh", "bash", "fish"][..]), (Platform::Windows, &["powershell", "pwsh", "BASH", "zsh", "fish"][..])] {
            for shell in list {
                let s = script(shell, p).unwrap();
                // every placeholder filled in
                for placeholder in ["{names}", "{help}", "{codecs}", "{completion}"] {
                    assert!(!s.contains(placeholder), "{shell} still has {placeholder}");
                }
                assert!(!s.ends_with('\n'));
            }
        }
        assert!(script("powershell", Platform::Mac).is_none());
        assert!(script("zsh", Platform::Mac).unwrap().starts_with("#compdef deepfield\n"));
        assert!(script("zsh", Platform::Windows).unwrap().starts_with("#compdef deepfield deepfield.exe\n"));
        assert!(!script("bash", Platform::Mac).unwrap().contains("tr -d"));
        assert!(script("fish", Platform::Windows).unwrap().contains("2>/dev/null | string trim -r -c \\r | string replace"));
        let o = run(&["tcsh".to_string()], Platform::Mac);
        assert_eq!((o.err.as_str(), o.code), ("deepfield: no completion for tcsh (zsh, bash, fish)\n", 1));
    }
}
