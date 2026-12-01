// `deepfield`: the command line. A console program, so shells wait for it and see its output.
// With no arguments it lists the commands; `deepfield launch` starts the wallpaper.

fn main() {
    deepfield::run_with_big_stack(|| {
        let args: Vec<String> = std::env::args().skip(1).collect();
        deepfield::run_cli(&args)
    }, |_| {})
}
