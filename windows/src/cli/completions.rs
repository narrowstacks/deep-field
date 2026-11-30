//! Shell completion scripts for `deepfield completion` (CLI/Completions.swift). They ask
//! `deepfield` itself for the commands, scenes, keys, presets and events, so they stay current as
//! those change. PowerShell is Windows' own; bash, zsh and fish are for Git Bash, MSYS2 and WSL
//! with Windows' PATH.

pub fn run(args: &[String]) -> Result<(), String> {
    let shell = args.first().ok_or("usage: deepfield completion powershell|bash|zsh|fish")?;
    let script = match shell.to_lowercase().as_str() {
        "powershell" | "pwsh" => POWERSHELL,
        "bash" => BASH,
        "zsh" => ZSH,
        "fish" => FISH,
        _ => return Err(format!("no completion for {shell} (powershell, bash, zsh, fish)")),
    };
    // zsh needs `#compdef` on the very first line
    println!("{}", script.trim());
    Ok(())
}

pub const POWERSHELL: &str = r#"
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

pub const ZSH: &str = r#"
#compdef deepfield deepfield.exe

_deepfield() {
  local -a cmds
  if (( CURRENT == 2 )); then
    cmds=(${(f)"$(deepfield help --commands 2>/dev/null | tr -d '\r')"})
    _describe 'command' cmds
    return
  fi
  local cmd=$words[2]
  case $cmd in
    scene)
      if (( CURRENT == 3 )); then
        compadd -- random ${(f)"$(deepfield scenes --names 2>/dev/null | tr -d '\r')"}
      else
        compadd -S '=' -- ${(f)"$(deepfield keys --all --names 2>/dev/null | tr -d '\r')"}
      fi ;;
    set)
      compadd -S '=' -- ${(f)"$(deepfield keys --all --names 2>/dev/null | tr -d '\r')"} ;;
    get|reset)
      compadd -- ${(f)"$(deepfield keys --all --names 2>/dev/null | tr -d '\r')"} ;;
    keys|presets)
      [[ $words[CURRENT-1] == --scene ]] && compadd -- ${(f)"$(deepfield scenes --names 2>/dev/null | tr -d '\r')"} ;;
    preset)
      if (( CURRENT == 3 )); then
        compadd -- apply save delete rename export import
      elif [[ $words[3] == (import|export) ]]; then
        _files
      else
        compadd -- ${(f)"$(deepfield presets --names 2>/dev/null | tr -d '\r')"}
        _files -g '*.deepfield'
      fi ;;
    event)
      compadd -- ${(f)"$(deepfield events --all --names 2>/dev/null | tr -d '\r')"} ;;
    schedule) compadd -- status on off next ;;
    login) compadd -- status on off ;;
    completion) compadd -- powershell bash zsh fish ;;
    help) compadd -- dev ${${(f)"$(deepfield help --commands 2>/dev/null | tr -d '\r')"}%%:*} ;;
    customize) compadd -- --section scene sky image system phone schedule ;;
    render)
      case $words[CURRENT-1] in
        --scene) compadd -- ${(f)"$(deepfield scenes --names 2>/dev/null | tr -d '\r')"} ;;
        --preset) compadd -- ${(f)"$(deepfield presets --names 2>/dev/null | tr -d '\r')"}; _files -g '*.deepfield' ;;
        --codec) compadd -- h264 hevc ;;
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

compdef _deepfield deepfield deepfield.exe
"#;

pub const BASH: &str = r#"
_deepfield() {
  local cur=${COMP_WORDS[COMP_CWORD]} prev=${COMP_WORDS[COMP_CWORD-1]}
  _df() { deepfield "$@" 2>/dev/null | tr -d '\r'; }
  if (( COMP_CWORD == 1 )); then
    COMPREPLY=($(compgen -W "$(_df help --commands | cut -d: -f1)" -- "$cur"))
    return
  fi
  case $prev in
    --scene) COMPREPLY=($(compgen -W "$(_df scenes --names)" -- "$cur")); return ;;
    --codec) COMPREPLY=($(compgen -W "h264 hevc" -- "$cur")); return ;;
    --section) COMPREPLY=($(compgen -W "scene sky image system phone schedule" -- "$cur")); return ;;
  esac
  case ${COMP_WORDS[1]} in
    scene)
      if (( COMP_CWORD == 2 )); then
        COMPREPLY=($(compgen -W "random $(_df scenes --names)" -- "$cur"))
      else
        compopt -o nospace; COMPREPLY=($(compgen -S = -W "$(_df keys --all --names)" -- "$cur"))
      fi ;;
    set) compopt -o nospace; COMPREPLY=($(compgen -S = -W "$(_df keys --all --names)" -- "$cur")) ;;
    get|reset) COMPREPLY=($(compgen -W "$(_df keys --all --names)" -- "$cur")) ;;
    preset)
      if (( COMP_CWORD == 2 )); then COMPREPLY=($(compgen -W "apply save delete rename export import" -- "$cur"))
      else COMPREPLY=($(compgen -f -- "$cur")); fi ;;
    event) COMPREPLY=($(compgen -W "$(_df events --all --names)" -- "$cur")) ;;
    schedule) COMPREPLY=($(compgen -W "status on off next" -- "$cur")) ;;
    login) COMPREPLY=($(compgen -W "status on off" -- "$cur")) ;;
    completion) COMPREPLY=($(compgen -W "powershell bash zsh fish" -- "$cur")) ;;
    customize) COMPREPLY=($(compgen -W "--section" -- "$cur")) ;;
    render)
      if [[ $cur == -* ]]; then
        COMPREPLY=($(compgen -W "--scene --preset --defaults --config --smooth --no-events --demo --size --scale --time --duration --fps --speed --loop --codec --bitrate --open --quiet" -- "$cur"))
      else
        COMPREPLY=($(compgen -W "image video timelapse" -- "$cur") $(compgen -f -- "$cur"))
      fi ;;
  esac
}
complete -F _deepfield deepfield deepfield.exe
"#;

pub const FISH: &str = r#"
function __deepfield_cmds; deepfield help --commands 2>/dev/null | string trim -r -c \r | string replace ':' \t; end
function __deepfield; deepfield $argv 2>/dev/null | string trim -r -c \r; end
complete -c deepfield -f
complete -c deepfield -n __fish_use_subcommand -a '(__deepfield_cmds)'
complete -c deepfield -n '__fish_seen_subcommand_from scene' -a 'random (__deepfield scenes --names)'
complete -c deepfield -n '__fish_seen_subcommand_from get reset' -a '(__deepfield keys --all --names)'
complete -c deepfield -n '__fish_seen_subcommand_from set' -a '(__deepfield keys --all --names | string replace -r \'$\' =)'
complete -c deepfield -n '__fish_seen_subcommand_from preset' -a 'apply save delete rename export import (__deepfield presets --names)'
complete -c deepfield -n '__fish_seen_subcommand_from event' -a '(__deepfield events --all --names)'
complete -c deepfield -n '__fish_seen_subcommand_from schedule' -a 'status on off next'
complete -c deepfield -n '__fish_seen_subcommand_from login' -a 'status on off'
complete -c deepfield -n '__fish_seen_subcommand_from completion' -a 'powershell bash zsh fish'
complete -c deepfield -n '__fish_seen_subcommand_from customize' -l section -x -a 'scene sky image system phone schedule'
complete -c deepfield -n '__fish_seen_subcommand_from render' -F -a 'image video timelapse'
complete -c deepfield -n '__fish_seen_subcommand_from render keys presets' -l scene -x -a '(__deepfield scenes --names)'
"#;
