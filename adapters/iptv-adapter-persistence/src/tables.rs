use redb::TableDefinition;

/**
 * Table definitions for the shared persistence database.
 *
 * redb table names are unique per database file, so they are declared in one
 * place to keep collisions visible. Existing names must not be renamed without
 * a migration, or previously stored user data becomes unreachable.
 */
pub(crate) const FAVORITES: TableDefinition<&str, &[u8]> = TableDefinition::new("favorites");
pub(crate) const RECENTS: TableDefinition<&str, &[u8]> = TableDefinition::new("recents");
