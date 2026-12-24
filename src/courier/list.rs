use std::collections::VecDeque;
use std::future::{Future, IntoFuture};
use std::marker::PhantomData;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::http::{Options, Transport};
use super::{CourierError, PageInfo};

/// One page of a list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Page<T> {
    /// The items, newest first.
    pub items: Vec<T>,
    /// Where you are. `next_cursor` is `None` on the last page.
    pub page: PageInfo,
}

/// What a list method returns. Use it in one of two ways; nothing is sent until you do.
///
/// ```no_run
/// use waysdrop::courier::{CourierClient, CourierError};
///
/// async fn run(courier: &CourierClient) -> Result<(), CourierError> {
///     // Every item, page after page.
///     let mut jobs = courier.list_jobs(None).items();
///     while let Some(job) = jobs.next().await {
///         println!("{}", job?.id);
///     }
///     // One page.
///     let first = courier.list_jobs(None).await?;
///     let next = first.page.next_cursor; // None on the last page
///     Ok(())
/// }
/// ```
#[must_use = "nothing is sent until you `.await` the list or ask for its items"]
pub struct CourierList<T> {
    pub(crate) transport: Arc<Transport>,
    pub(crate) operation: &'static str,
    pub(crate) path: Result<String, String>,
    pub(crate) query: Vec<(&'static str, String)>,
    pub(crate) options: Options,
    pub(crate) item: PhantomData<fn() -> T>,
}

impl<T> CourierList<T> {
    /// How long one try of each page may take. Default: the client's `timeout`.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.options.timeout = Some(timeout);
        self
    }

    /// Your own id for these calls, to find them in your logs and ours.
    pub fn correlation_id(mut self, id: impl Into<String>) -> Self {
        self.options.correlation_id = Some(id.into());
        self
    }

    /// Every item over all pages, with the same filters. A page is fetched when you get there.
    pub fn items(self) -> CourierItems<T> {
        CourierItems {
            list: self,
            buffer: VecDeque::new(),
            done: false,
        }
    }

    fn set_cursor(&mut self, cursor: String) {
        self.query.retain(|(name, _)| *name != "cursor");
        self.query.push(("cursor", cursor));
    }
}

impl<T: DeserializeOwned + Send + 'static> CourierList<T> {
    async fn fetch(&self) -> Result<Page<T>, CourierError> {
        let request = self.request();
        self.transport
            .send(request, self.options.clone(), None)
            .await
    }
}

impl<T: DeserializeOwned + Send + 'static> IntoFuture for CourierList<T> {
    type Output = Result<Page<T>, CourierError>;
    type IntoFuture = Pin<Box<dyn Future<Output = Self::Output> + Send>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move { self.fetch().await })
    }
}

/// All items of a list: `while let Some(item) = items.next().await { let item = item?; }`.
///
/// It is not a `futures` `Stream` (this crate does not depend on that), but `next` has the
/// same shape and can be dropped and called again without losing an item.
#[must_use = "call `next().await`"]
pub struct CourierItems<T> {
    list: CourierList<T>,
    buffer: VecDeque<T>,
    done: bool,
}

impl<T: DeserializeOwned + Send + 'static> CourierItems<T> {
    /// The next item; `None` when there is no more. After an error there is no more.
    pub async fn next(&mut self) -> Option<Result<T, CourierError>> {
        loop {
            if let Some(item) = self.buffer.pop_front() {
                return Some(Ok(item));
            }
            if self.done {
                return None;
            }
            // Nothing changes before the answer is here, so dropping this future is safe.
            match self.list.fetch().await {
                Ok(page) => {
                    self.buffer = page.items.into();
                    match page.page.next_cursor.filter(|c| !c.is_empty()) {
                        Some(cursor) => self.list.set_cursor(cursor),
                        None => self.done = true,
                    }
                }
                Err(error) => {
                    self.done = true;
                    return Some(Err(error));
                }
            }
        }
    }
}
