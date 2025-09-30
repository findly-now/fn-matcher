# Multi-stage build for fn-matcher service
FROM rust:1.82-bullseye as builder

# Install dependencies for Kafka and PostgreSQL
RUN apt-get update && apt-get install -y \
    cmake \
    librdkafka-dev \
    libssl-dev \
    pkg-config \
    curl \
    && rm -rf /var/lib/apt/lists/*

# Create app directory
WORKDIR /app

# Copy Cargo files (Cargo.lock may not exist)
COPY Cargo.toml ./
COPY Cargo.loc[k] ./

# Copy source code
COPY src ./src
COPY migrations ./migrations

# Build the application
RUN cargo build --release

# Production stage
FROM debian:bullseye-slim AS production

# Install runtime dependencies
RUN apt-get update && apt-get install -y \
    ca-certificates \
    librdkafka1 \
    libssl1.1 \
    curl \
    && rm -rf /var/lib/apt/lists/*

# Create app user
RUN groupadd -r app && useradd -r -g app app

# Create app directory
WORKDIR /app

# Copy the built binary
COPY --from=builder /app/target/release/fn-matcher /app/fn-matcher

# Copy migrations
COPY --from=builder /app/migrations /app/migrations

# Change ownership
RUN chown -R app:app /app

# Switch to app user
USER app

# Expose port (corrected to match configuration)
EXPOSE 3000

# Health check
HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --retries=3 \
    CMD curl -f http://localhost:3000/health || exit 1

# Run the application
CMD ["./fn-matcher"]

# Development stage
FROM rust:1.82-bullseye AS development

# Install development dependencies
RUN apt-get update && apt-get install -y \
    cmake \
    librdkafka-dev \
    libssl-dev \
    pkg-config \
    curl \
    wget \
    postgresql-client \
    redis-tools \
    git \
    vim \
    && rm -rf /var/lib/apt/lists/*

# Create app user
RUN groupadd -r app && useradd -r -g app app

# Create app directory
WORKDIR /app

# Create cargo cache directory for app user
RUN mkdir -p /home/app/.cargo && chown -R app:app /home/app/.cargo

# Change ownership
RUN chown -R app:app /app

# Set cargo home for app user
ENV CARGO_HOME=/home/app/.cargo

# Copy Cargo files (Cargo.lock may not exist)
COPY --chown=app:app Cargo.toml ./
COPY --chown=app:app Cargo.loc[k] ./

# Switch to app user
USER app

# Install cargo-watch for hot reload (as app user)
RUN cargo install cargo-watch

# Copy source code (this will be mounted as volume in development)
COPY --chown=app:app . .

# Expose ports
EXPOSE 3000
EXPOSE 9092

# Health check
HEALTHCHECK --interval=30s --timeout=10s --start-period=30s --retries=3 \
    CMD curl -f http://localhost:3000/health || exit 1

# Development command with hot reload
CMD ["cargo", "watch", "-x", "run"]