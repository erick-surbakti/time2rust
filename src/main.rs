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
// Deserialize is added too, so we can read todos back from the JSON file
#[derive(Serialize, Deserialize, Clone)]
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

const DATA_FILE: &str = "todos.json";

// Read todos from disk. If the file is missing or broken, start with an empty list.
fn load_data() -> AppData {
    let todos: Vec<Todo> = std::fs::read_to_string(DATA_FILE)
        .ok() // Result -> Option: we don't care *why* it failed, just that it did
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    // Continue numbering after the highest id we already have
    let next_id = todos.iter().map(|t| t.id).max().unwrap_or(0);
    AppData { todos, next_id }
}

// Write todos to disk. `&AppData` = we only borrow it, we don't take ownership.
fn save_data(data: &AppData) {
    match serde_json::to_string_pretty(&data.todos) {
        Ok(json) => {
            if let Err(e) = std::fs::write(DATA_FILE, json) {
                eprintln!("Could not save {DATA_FILE}: {e}");
            }
        }
        Err(e) => eprintln!("Could not serialize todos: {e}"),
    }
}

#[tokio::main] // turns main into an async function that tokio can run
async fn main() {
    let state: Shared = Arc::new(Mutex::new(load_data()));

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
    save_data(&data);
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
            let updated = todo.clone();
            save_data(&data);
            Ok(Json(updated))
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
            save_data(&data);
            StatusCode::OK
        }
        None => StatusCode::NOT_FOUND,
    }
}

async fn delete_todo(State(state): State<Shared>, Path(id): Path<u32>) -> StatusCode {
    let mut data = state.lock().unwrap();
    data.todos.retain(|t| t.id != id);
    save_data(&data);
    StatusCode::OK
}
