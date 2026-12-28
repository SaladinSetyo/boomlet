fn main() {
    glib_build_tools::compile_resources(&["data"], "data/boomlet.gresource.xml", "boomlet.gresource");
}
