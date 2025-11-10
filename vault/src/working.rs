use hyper::body::Incoming as IncomingBody;
use http_body_util::combinators::BoxBody;
use hyper::Error as HyperError;
use futures_util::stream;
use hyper::client::conn::http1 as client_http1;
use hyper::server::conn::http1 as server_http1;
use tokio::net::TcpStream;
use hyper::service::service_fn;
use hyper::{Request, Response, Uri};
use http_body_util::Full;
use std::io;
use http_body_util::BodyExt;
use std::convert::Infallible;
use bytes::Bytes;
use hyper_util::rt::TokioIo;
use std::net::SocketAddr;
use tokio::net::TcpListener;

static BACKEND: &str = "http://127.0.0.1:8080"; // Change to your backend


async fn proxy(req: Request<IncomingBody>) -> Result<Response<BoxBody<Bytes, HyperError>>, Infallible> {
	// Build the URI for the backend
	let backend_uri = format!(
		"{}{}",
		BACKEND,
		req.uri().path_and_query().map(|x| x.as_str()).unwrap_or("/")
	);
	let uri: Uri = backend_uri.parse().unwrap();

	// Build new request for backend
	let mut new_req = Request::builder()
		.method(req.method())
		.uri(uri)
		.version(req.version());
	for (k, v) in req.headers() {
		new_req = new_req.header(k, v);
	}
	// Use the incoming request body as the body for the backend request (streamed)
	let new_req = new_req.body(req.into_body()).unwrap();

	// Connect to backend
	let backend_addr = BACKEND.split("//").nth(1).unwrap_or("127.0.0.1:8080");
	match TcpStream::connect(backend_addr).await {
		Ok(stream) => {
			let io = TokioIo::new(stream);
			let handshake = client_http1::handshake(io).await;
			let (mut sender, conn) = match handshake {
				Ok(parts) => parts,
				Err(_) => {
					return Ok(Response::builder()
						.status(502)
						.body(BoxBody::new(
							Full::new(Bytes::from_static(b"Bad Gateway"))
								.map_err(|_: Infallible| unreachable!())
						))
						.unwrap());
				}
			};
			// Spawn the connection driver
			tokio::spawn(async move {
				if let Err(e) = conn.await {
					eprintln!("Backend connection error: {e}");
				}
			});
			match sender.send_request(new_req).await {
				Ok(res) => {
					// Stream the backend response body directly to the client
					let (parts, body) = res.into_parts();
					Ok(Response::from_parts(parts, BoxBody::new(body)))
				},
				Err(_) => {
					Ok(Response::builder()
						.status(502)
						.body(BoxBody::new(
							Full::new(Bytes::from_static(b"Bad Gateway"))
								.map_err(|_: Infallible| unreachable!())
						))
						.unwrap())
				},
			}
		}
		Err(_) => {
			Ok(Response::builder()
				.status(502)
				.body(BoxBody::new(
					Full::new(Bytes::from_static(b"Bad Gateway"))
						.map_err(|_: Infallible| unreachable!())
				))
				.unwrap())
		}
	}
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
	let addr: SocketAddr = "0.0.0.0:3000".parse()?;
	let listener = TcpListener::bind(addr).await?;
	println!("Proxy listening on http://{}", addr);

	loop {
		let (stream, _) = listener.accept().await?;
		tokio::spawn(async move {
			if let Err(err) = server_http1::Builder::new()
				.serve_connection(TokioIo::new(stream), service_fn(proxy))
				.await
			{
				eprintln!("Error serving connection: {:?}", err);
			}
		});
	}
}
