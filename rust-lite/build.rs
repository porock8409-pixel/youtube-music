// exe에 앱 아이콘 리소스(app.rc → assets/app.ico)를 넣는다. 탐색기·zip 안 exe 아이콘, 그리고 창·트레이가 Icon::from_resource(1)로 크기별로 읽는다
fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=assets/app.ico");
    embed_resource::compile("app.rc", embed_resource::NONE).manifest_optional().unwrap();
}
