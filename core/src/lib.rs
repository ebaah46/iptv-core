pub mod domain;
pub mod ports;

pub mod facade;
pub mod services;

pub use domain::CatalogSnapshot;
pub use ports::{FavoritesStore, RecentsStore};
pub use services::{
    CatalogQuery, CatalogSource, CategoryMatch, FavoritesService, GuideService,
    IptvFavoritesService, IptvGuideService, IptvRecentsService, LoadOutcome, RecentsService,
};
