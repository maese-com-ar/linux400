#[cfg(feature = "postgres-libpq")]
#[test]
fn existing_libpq_library_loads_without_a_database_connection() {
    let version = l400_sql_session::libpq::library_version();
    assert!(version >= 170000);
    println!("libpq client library version {version}; NO SQL CONNECTION/EXECUTION");
    assert!(l400_sql_session::libpq::LibpqDriver::connect("").is_err());
}
