# fn-matcher

## Service Overview

High-performance Rust service that provides intelligent matching between lost and found items using multi-factor analysis with PostGIS spatial queries. Deployed on GKE with auto-scaling capabilities to handle CPU-intensive matching operations at scale.

### Key Features
- **Multi-factor matching algorithm** with configurable weights (40% location, 35% visual, 15% text, 10% temporal)
- **PostGIS spatial indexing** for efficient geospatial queries up to 50km radius
- **Real-time event processing** via Kafka for immediate match detection
- **Redis caching layer** for optimized performance on repeated queries
- **Confidence-based actions** with automatic matching at >85% confidence

## Prerequisites

### Local Development
- Rust 1.82+ with cargo
- PostgreSQL 14+ with PostGIS 3.0+ extension
- Redis 7.0+
- Kafka/Redpanda cluster
- Docker & Docker Compose

### GKE Deployment
- GKE cluster with n2-standard-4 nodes minimum
- Cloud SQL PostgreSQL instance with PostGIS enabled
- Memorystore Redis instance
- Confluent Cloud Kafka cluster
- GCR repository access

## Environment Variables

### Core Configuration
```bash
# Service Configuration
RUST_ENV=development|production
SERVICE_PORT=8080
SERVICE_HOST=0.0.0.0

# Database (PostgreSQL with PostGIS)
DATABASE_URL=postgresql://user:pass@host:5432/matcher_db
DB_MAX_CONNECTIONS=30              # 10 (dev) | 30 (prod)
DB_MIN_CONNECTIONS=10              # 5 (dev) | 10 (prod)
DB_ACQUIRE_TIMEOUT=30
DB_IDLE_TIMEOUT=600                # 300 (dev) | 600 (prod)

# Redis Cache
REDIS_URL=redis://host:6379/0
REDIS_MAX_CONNECTIONS=20           # 10 (dev) | 20 (prod)
CACHE_TTL_SECONDS=3600             # 1800 (dev) | 3600 (prod)
```

### Kafka Configuration
```bash
KAFKA_BROKERS=broker1:9092,broker2:9092
KAFKA_SECURITY_PROTOCOL=SASL_SSL
KAFKA_SASL_USERNAME=${KAFKA_USERNAME}
KAFKA_SASL_PASSWORD=${KAFKA_PASSWORD}
KAFKA_CONSUMER_GROUP=fn-matcher-{env}
KAFKA_POSTS_TOPIC=posts.events
KAFKA_MATCHES_TOPIC=posts.matching
```

### Matching Algorithm Configuration
```bash
# Weight Distribution (must sum to 1.0)
MATCHING_LOCATION_WEIGHT=0.40      # Proximity via PostGIS ST_Distance
MATCHING_VISUAL_WEIGHT=0.35        # Image similarity from AI service
MATCHING_TEXT_WEIGHT=0.15          # Text similarity (TF-IDF)
MATCHING_TEMPORAL_WEIGHT=0.10      # Time proximity scoring

# Confidence Thresholds
AUTO_MATCH_THRESHOLD=0.85          # Automatic match notification
HIGH_CONFIDENCE_THRESHOLD=0.70     # High priority review
MEDIUM_CONFIDENCE_THRESHOLD=0.50   # Standard review
LOW_CONFIDENCE_THRESHOLD=0.30      # Background suggestion

# Spatial Search Configuration
DEFAULT_SEARCH_RADIUS_KM=5.0       # Initial search radius
MAX_SEARCH_RADIUS_KM=50.0          # Maximum expansion limit
```

### Performance Tuning
```bash
# Concurrency Control
MAX_CONCURRENT_MATCHES=100         # 50 (dev) | 100 (prod)
MATCH_BATCH_SIZE=50                # 25 (dev) | 50 (prod)
PROCESSING_TIMEOUT_SECONDS=30      # 60 (dev) | 30 (prod)

# Monitoring
LOG_LEVEL=info                     # debug (dev) | info (prod)
METRICS_ENABLED=true
METRICS_PORT=9090
HEALTH_CHECK_ENABLED=true
TRACING_ENABLED=true               # false (dev) | true (prod)

# Feature Flags
ENABLE_AI_MATCHING=true
ENABLE_CACHE=true
ENABLE_SPATIAL_INDEX=true
```

## CI/CD Pipeline

### GitHub Actions Workflow
```yaml
# .github/workflows/matcher-deploy.yml
name: Deploy fn-matcher

on:
  push:
    branches: [main]
    paths:
      - 'fn-matcher/**'
      - '.github/workflows/matcher-deploy.yml'

jobs:
  test:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v3
      - uses: actions-rs/toolchain@v1
        with:
          toolchain: stable
      - run: |
          cd fn-matcher
          cargo test --all-features
          cargo clippy -- -D warnings

  build:
    needs: test
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v3
      - uses: google-github-actions/setup-gcloud@v1
      - run: |
          docker build -t gcr.io/$PROJECT_ID/fn-matcher:$GITHUB_SHA \
                       -t gcr.io/$PROJECT_ID/fn-matcher:latest \
                       --target production \
                       fn-matcher/
          docker push gcr.io/$PROJECT_ID/fn-matcher:$GITHUB_SHA
          docker push gcr.io/$PROJECT_ID/fn-matcher:latest

  deploy:
    needs: build
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v3
      - uses: google-github-actions/get-gke-credentials@v1
      - run: |
          kubectl set image deployment/matcher \
            matcher=gcr.io/$PROJECT_ID/fn-matcher:$GITHUB_SHA \
            -n findly
          kubectl rollout status deployment/matcher -n findly
```

## Deployment Commands

### Local Development
```bash
# Start dependencies
make docker-up

# Run with hot reload
make dev

# Run tests
make test

# E2E testing with PostGIS
make e2e-test
```

### Helm Deployment to GKE
```bash
# Install/Upgrade with Helm
helm upgrade --install fn-matcher ./charts/fn-matcher \
  --namespace findly \
  --values ./charts/fn-matcher/values-${ENV}.yaml \
  --set image.tag=${VERSION} \
  --set database.url=${DATABASE_URL} \
  --set redis.url=${REDIS_URL}

# Rollback if needed
helm rollback fn-matcher -n findly

# Check deployment status
kubectl get pods -n findly -l app=matcher
kubectl describe deployment matcher -n findly
```

### Manual Kubernetes Deployment
```bash
# Apply configurations
kubectl apply -f k8s/base/matcher-deployment.yaml
kubectl apply -f k8s/base/matcher-service.yaml
kubectl apply -f k8s/base/matcher-networkpolicy.yaml

# Scale deployment
kubectl scale deployment matcher --replicas=5 -n findly

# Update image
kubectl set image deployment/matcher \
  matcher=gcr.io/${PROJECT_ID}/fn-matcher:${VERSION} \
  -n findly

# Monitor rollout
kubectl rollout status deployment/matcher -n findly
kubectl rollout history deployment/matcher -n findly
```

## Health Check Endpoints

### Liveness Probe
```bash
GET /health/live
```
Checks if the service is running. Returns 200 if alive.

### Readiness Probe
```bash
GET /health/ready
```
Validates:
- Database connectivity (PostGIS)
- Redis connection
- Kafka consumer status
- Spatial index availability

### Metrics Endpoint
```bash
GET /metrics
```
Prometheus-compatible metrics:
- `matcher_requests_total` - Total API requests
- `matcher_matches_created` - Matches created
- `matcher_confidence_distribution` - Confidence score histogram
- `matcher_spatial_query_duration` - PostGIS query latency
- `matcher_algorithm_execution_time` - Matching algorithm performance

## Performance Monitoring

### Key Metrics for CPU-Intensive Operations

#### Resource Utilization
```bash
# Monitor CPU usage
kubectl top pods -n findly -l app=matcher

# Check resource limits
kubectl describe pod -n findly -l app=matcher | grep -A 3 "Limits:"
```

#### PostGIS Query Performance
```sql
-- Monitor spatial index usage
SELECT
  schemaname,
  tablename,
  indexname,
  idx_scan,
  idx_tup_read,
  idx_tup_fetch
FROM pg_stat_user_indexes
WHERE indexname LIKE '%spatial%';

-- Check slow spatial queries
SELECT
  query,
  calls,
  mean_exec_time,
  max_exec_time
FROM pg_stat_statements
WHERE query LIKE '%ST_Distance%'
ORDER BY mean_exec_time DESC
LIMIT 10;
```

#### Algorithm Performance Tuning
```bash
# Profile CPU hotspots
cargo flamegraph --bin fn-matcher

# Benchmark matching algorithm
cargo bench --bench matching_algorithm

# Monitor tokio runtime metrics
TOKIO_CONSOLE_BIND=0.0.0.0:6669 cargo run
```

### Horizontal Pod Autoscaling
```yaml
# HPA configuration for CPU-intensive workload
apiVersion: autoscaling/v2
kind: HorizontalPodAutoscaler
metadata:
  name: matcher-hpa
spec:
  scaleTargetRef:
    apiVersion: apps/v1
    kind: Deployment
    name: matcher
  minReplicas: 2
  maxReplicas: 10
  metrics:
  - type: Resource
    resource:
      name: cpu
      target:
        type: Utilization
        averageUtilization: 70
  - type: Pods
    pods:
      metric:
        name: matcher_algorithm_execution_time
      target:
        type: AverageValue
        averageValue: "500m"  # Target <500ms
```

## Troubleshooting

### Common Rust/PostGIS Issues on K8s

#### 1. PostGIS Extension Not Available
```bash
# Check PostGIS installation
kubectl exec -it postgres-pod -n findly -- psql -U postgres -c "SELECT PostGIS_version();"

# Enable extension if missing
kubectl exec -it postgres-pod -n findly -- psql -U postgres -d matcher_db -c "CREATE EXTENSION IF NOT EXISTS postgis;"
```

#### 2. High Memory Usage from Spatial Queries
```bash
# Check memory consumption
kubectl top pod matcher-xxx -n findly

# Adjust GEOS buffer settings
export GEOS_BUFFER_PARAMS="quadsegs=8"

# Optimize spatial index
kubectl exec -it postgres-pod -n findly -- psql -U postgres -d matcher_db -c "VACUUM ANALYZE spatial_table;"
```

#### 3. Tokio Runtime Panics
```bash
# Check panic logs
kubectl logs -n findly deployment/matcher --tail=100 | grep PANIC

# Increase runtime worker threads
export TOKIO_WORKER_THREADS=8

# Enable tokio console for debugging
kubectl port-forward -n findly deployment/matcher 6669:6669
tokio-console
```

#### 4. Kafka Consumer Lag
```bash
# Check consumer group status
kubectl exec -it kafka-0 -n kafka -- kafka-consumer-groups.sh \
  --bootstrap-server localhost:9092 \
  --group fn-matcher-prod \
  --describe

# Reset consumer offset if needed
kubectl exec -it kafka-0 -n kafka -- kafka-consumer-groups.sh \
  --bootstrap-server localhost:9092 \
  --group fn-matcher-prod \
  --topic posts.events \
  --reset-offsets --to-earliest \
  --execute
```

#### 5. Redis Connection Pool Exhaustion
```bash
# Monitor Redis connections
kubectl exec -it redis-master-0 -n redis -- redis-cli CLIENT LIST | wc -l

# Check pool configuration
kubectl logs -n findly deployment/matcher | grep "redis pool"

# Adjust connection pool size
kubectl set env deployment/matcher REDIS_MAX_CONNECTIONS=50 -n findly
```

### Performance Optimization Tips

1. **Spatial Index Optimization**
   - Use GIST indexes for PostGIS columns
   - Partition tables by geographic region for large datasets
   - Use ST_DWithin instead of ST_Distance for filtering

2. **Rust Optimization**
   - Enable LTO (Link Time Optimization) in release builds
   - Use `jemalloc` allocator for better memory performance
   - Profile with `cargo-flamegraph` to identify bottlenecks

3. **Caching Strategy**
   - Cache post metadata in Redis with spatial bloom filters
   - Use read-through cache pattern for frequently accessed matches
   - Implement cache warming for popular search areas

4. **Batch Processing**
   - Process matches in batches to reduce database round trips
   - Use prepared statements for repeated queries
   - Implement connection pooling with `sqlx`

## Documentation
- [System Architecture](/fn-docs/ARCHITECTURE.md)
- [Domain Architecture](/fn-docs/matcher/domain-architecture.md)
- [API Documentation](/fn-docs/matcher/api-documentation.md)
- [Matching Flow Diagrams](/fn-docs/matcher/matching-flow-diagrams.md)

## Quick Start
```bash
# Local development
docker build -t fn-matcher .
docker run -e ENV=dev -p 8003:8003 fn-matcher

# GKE deployment
gcloud container clusters get-credentials findly-cluster --zone=us-central1-a
kubectl apply -k k8s/environments/production
```