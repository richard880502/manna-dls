use axum::Router;
use tokio::{net::TcpListener, task::JoinHandle};

pub async fn bind() -> (TcpListener, String) {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind test stub");
    let address = listener.local_addr().expect("stub address");
    (listener, format!("http://{address}"))
}

pub async fn serve(router: Router) -> (String, JoinHandle<()>) {
    let (listener, url) = bind().await;
    let server = tokio::spawn(async move {
        axum::serve(listener, router)
            .await
            .expect("serve test stub");
    });
    (url, server)
}
