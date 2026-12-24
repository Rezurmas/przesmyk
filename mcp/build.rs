/// Świeży Windows nie ma biblioteki VCRUNTIME140.dll. Główny program ma ją w środku dzięki Tauri, a ten musi zadbać o siebie sam.
fn main() {
    static_vcruntime::metabuild();
}
