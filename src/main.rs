use std::sync::{Arc, Mutex};

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::Html,
    routing::{delete, get, put},
    Json, Router,
};
use serde::{Deserialize, Serialize};

// A struct is Rust's way of grouping data.
// `derive` auto-generates code: Serialize = struct -> JSON, Clone = allows .clone()
#[derive(Serialize, Clone)]
struct Todo {
    id: u32,
    text: String,
    done: bool,
}

// What the browser sends us when creating a todo. Deserialize = JSON -> struct
#[derive(Deserialize)]
struct NewTodo {
    text: String,
}

// Shared app memory. Arc = shareable across threads, Mutex = only one writer at a time.
#[derive(Default)]
struct AppData {
    todos: Vec<Todo>,
    next_id: u32,
}
type Shared = Arc<Mutex<AppData>>;

#[tokio::main] // turns main into an async function that tokio can run
async fn main() {
    let state: Shared = Arc::new(Mutex::new(AppData::default()));

    // The router maps URL + HTTP method -> handler function
    let app = Router::new()
        .route("/", get(index))
        .route("/api/todos", get(list_todos).post(add_todo))
        .route("/api/todos/{id}", delete(delete_todo).put(toggle_todo))
        .route("/api/todos/{id}/text", put(edit_todo))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await.unwrap();
    println!("Running on http://127.0.0.1:3000");
    axum::serve(listener, app).await.unwrap();
}

// include_str! embeds the HTML file into the program at compile time
async fn index() -> Html<&'static str> {
    Html(include_str!("../static/index.html"))
}

// State(state) pulls the shared memory out; Json(...) turns our data into a JSON response
async fn list_todos(State(state): State<Shared>) -> Json<Vec<Todo>> {
    let data = state.lock().unwrap();
    Json(data.todos.clone())
}

// Result<T, E> is Rust's way of saying "this can succeed (Ok) or fail (Err)".
// Here the error side is a status code + message that axum turns into an HTTP response.
fn clean_text(raw: &str) -> Result<String, (StatusCode, String)> {
    let text = raw.trim();
    if text.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "Text cannot be empty".to_string()));
    }
    if text.len() > 200 {
        return Err((StatusCode::BAD_REQUEST, "Text is too long (max 200)".to_string()));
    }
    Ok(text.to_string())
}

async fn add_todo(
    State(state): State<Shared>,
    Json(input): Json<NewTodo>,
) -> Result<Json<Todo>, (StatusCode, String)> {
    // The `?` means: if this is an Err, return it from the function right now
    let text = clean_text(&input.text)?;
    let mut data = state.lock().unwrap();
    data.next_id += 1;
    let todo = Todo {
        id: data.next_id,
        text,
        done: false,
    };
    data.todos.push(todo.clone());
    Ok(Json(todo))
}

async fn edit_todo(
    State(state): State<Shared>,
    Path(id): Path<u32>,
    Json(input): Json<NewTodo>,
) -> Result<Json<Todo>, (StatusCode, String)> {
    let text = clean_text(&input.text)?;
    let mut data = state.lock().unwrap();
    match data.todos.iter_mut().find(|t| t.id == id) {
        Some(todo) => {
            todo.text = text;
            Ok(Json(todo.clone()))
        }
        None => Err((StatusCode::NOT_FOUND, "Todo not found".to_string())),
    }
}

async fn toggle_todo(State(state): State<Shared>, Path(id): Path<u32>) -> StatusCode {
    let mut data = state.lock().unwrap();
    // `Option` is how Rust says "maybe nothing": Some(x) or None
    match data.todos.iter_mut().find(|t| t.id == id) {
        Some(todo) => {
            todo.done = !todo.done;
            StatusCode::OK
        }
        None => StatusCode::NOT_FOUND,
    }
}

async fn delete_todo(State(state): State<Shared>, Path(id): Path<u32>) -> StatusCode {
    let mut data = state.lock().unwrap();
    data.todos.retain(|t| t.id != id);
    StatusCode::OK
}
